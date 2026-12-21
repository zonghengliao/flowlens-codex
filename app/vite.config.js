import { defineConfig } from 'vite';

// FlowLens Codex 前端：原生 ES 模块 + CSS，无框架运行时。
export default defineConfig({
  clearScreen: false,
  server: { port: 5173, strictPort: true, host: '127.0.0.1', watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'safari15', outDir: 'dist', emptyOutDir: true, sourcemap: false }
});
