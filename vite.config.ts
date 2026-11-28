import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { fileURLToPath, URL } from "node:url";
import pkg from "./package.json";

// Tauri 前端构建配置
// https://vitejs.dev/config/
export default defineConfig({
  plugins: [vue()],
  resolve: {
    // 插件源码在仓库内预览时复用宿主组件与类型；插件独立构建仍以自己的 vite.config.ts 为准。
    alias: { "@host": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  clearScreen: false,
  // 版本号单一来源：package.json → 构建期注入 __APP_VERSION__
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  server: {
    port: 1420,
    strictPort: true,
    // 不要监听 Rust 侧目录：src-tauri/target 里的产物会被 cargo 锁定，
    // Vite 的文件监听会抛 EBUSY，导致 beforeDevCommand 直接失败。
    watch: {
      ignored: ["**/src-tauri/**", "**/plugin-sdk/**/target/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "chrome105",
    minify: "esbuild",
    sourcemap: false,
    outDir: "dist",
  },
});
