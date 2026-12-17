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
    // 插件图标共 88 个小 SVG，默认 4 KiB 阈值会把全部 SVG 内联进 ToolIcon.js（~123 KB）。
    // 禁止内联 plugin-icons 后，WebView2 仅按当前页面实际渲染的图标加载本地静态资源。
    assetsInlineLimit(filePath) {
      if (filePath.replace(/\\/g, "/").includes("/src/assets/plugin-icons/")) {
        return false;
      }
      return undefined;
    },
    rollupOptions: {
      output: {
        // 所有窗口共享的框架依赖单独稳定成块；页面与内建工具继续按动态 import 分块。
        manualChunks(id) {
          if (id.includes("/node_modules/@vue/") || id.includes("/node_modules/vue/")) {
            return "vue-core";
          }
          if (id.includes("/node_modules/@tauri-apps/api/")) {
            return "tauri-api";
          }
        },
      },
    },
  },
});
