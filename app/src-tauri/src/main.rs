// 发布版入口：隐藏终端窗口（仅影响 Windows），调用库的 run()
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    flowlens_codex_lib::run();
}
