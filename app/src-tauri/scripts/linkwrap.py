#!/usr/bin/env python3
"""Linker wrapper for macOS 27 / Xcode 27 (ld-27200) Mach-O string pool bug.

ld-27200 can lay out the LINKEDIT string pool (LC_SYMTAB.stroff) at 4 (mod 8);
dyld then refuses the dylib ("mis-aligned LINKEDIT string pool, fileOffset=…")
and rustc reports `can't find crate for `<x>_derive``.

This wrapper runs the real C compiler/linker unchanged, then — only when the
produced Mach-O has an unaligned string table at EOF — re-roots the string
table at the next 8-byte aligned offset, extends __LINKEDIT, and re-applies
the ad-hoc signature. Anything it does not recognise is left alone.

NOTE: rustc's `strip = "symbols"` profile option runs strip *after* linking
and re-creates the misalignment, so release profiles must NOT strip.
Set FLOWLENS_LINKWRAP_LOG=<file> to record what the wrapper did.
"""
import os
import struct
import subprocess
import sys

REAL_CC = os.environ.get("FLOWLENS_REAL_CC", "/usr/bin/cc")
MH_MAGIC_64 = 0xFEEDFACF
LC_SYMTAB = 0x2
LC_SEGMENT_64 = 0x19


def output_path(args):
    for i, a in enumerate(args):
        if a == "-o" and i + 1 < len(args):
            return args[i + 1]
        if a.startswith("-o") and len(a) > 2:
            return a[2:]
    return None


def symtab_probe(path):
    """Return (kind, stroff, strsize) with kind in ok/misaligned/none."""
    try:
        with open(path, "rb") as f:
            b = f.read()
    except OSError:
        return ("none", 0, 0)
    if len(b) < 32 or struct.unpack_from("<I", b, 0)[0] != MH_MAGIC_64:
        return ("none", 0, 0)
    ncmds = struct.unpack_from("<I", b, 16)[0]
    off = 32
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", b, off)
        if cmd == LC_SYMTAB:
            _symoff, _nsyms, stroff, strsize = struct.unpack_from("<IIII", b, off + 8)
            return ("misaligned" if stroff % 8 else "ok", stroff, strsize)
        off += size
    return ("none", 0, 0)


def realign(path, stroff, strsize):
    with open(path, "rb") as f:
        b = f.read()
    if stroff + strsize != len(b):
        return "skip: strtab not at EOF"
    new_off = (stroff + 7) & ~7
    pad = new_off - stroff
    out = bytearray(b[:stroff]) + b"\0" * (pad + strsize)
    out[new_off:new_off + strsize] = b[stroff:stroff + strsize]
    # re-find LC_SYMTAB / __LINKEDIT offsets (same layout as before)
    ncmds = struct.unpack_from("<I", out, 16)[0]
    off = 32
    symtab = linkedit = None
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", out, off)
        if cmd == LC_SYMTAB:
            symtab = off
        elif cmd == LC_SEGMENT_64:
            if bytes(out[off + 8:off + 24]).rstrip(b"\0") == b"__LINKEDIT":
                linkedit = off
        off += size
    struct.pack_into("<I", out, symtab + 16, new_off)
    if linkedit is not None:
        old_size = struct.unpack_from("<Q", out, linkedit + 48)[0]
        struct.pack_into("<Q", out, linkedit + 48, old_size + pad)
    with open(path, "wb") as f:
        f.write(bytes(out))
    return f"fixed: stroff {stroff:#x} -> {new_off:#x}"


def main():
    args = sys.argv[1:]
    rc = subprocess.call([REAL_CC] + args)
    if rc != 0:
        return rc
    out = output_path(args)
    if not out or not os.path.isfile(out):
        return 0
    log = os.environ.get("FLOWLENS_LINKWRAP_LOG")

    def note(msg):
        if log:
            with open(log, "a") as lf:
                lf.write(f"{os.path.basename(out)}: {msg}\n")

    try:
        kind, stroff, strsize = symtab_probe(out)
        if kind != "misaligned":
            note(f"{kind} stroff={stroff}")
            return 0
        note(f"misaligned stroff={stroff} -> fixing")
        subprocess.call(["codesign", "--remove-signature", out],
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        msg = realign(out, stroff, strsize)
        rc2 = subprocess.call(["codesign", "-s", "-", "-f", out],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        note(f"{msg} resign={rc2}")
    except Exception as e:  # never break a working build over the post-step
        note(f"post-step skipped: {e!r}")
        sys.stderr.write(f"linkwrap: post-step skipped ({e})\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
