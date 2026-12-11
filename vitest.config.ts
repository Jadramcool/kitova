import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config";

/**
 * 测试配置。
 *
 * 复用生产构建的插件与 `define`（`__APP_VERSION__` 这类构建期常量在组件里会被读到），
 * 只补一个 `test` 段。
 *
 * 为什么不把 `test` 直接写进 `vite.config.ts`：那样 `vite build` 的配置就多了一个
 * 只有测试才需要的依赖面。分开之后，构建配置完全不认识 vitest。
 *
 * 环境用 `happy-dom` 而不是 `jsdom`：本项目只用到 `localStorage` / `document` /
 * `window.matchMedia` 这几个 API，happy-dom 启动更快、依赖更少。
 */
export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      environment: "happy-dom",
      include: [
        "src/**/*.test.ts",
        "plugin-sdk/market/packages/qrcode-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/text-kit-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/image-toolkit-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/file-toolkit-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/api-workbench-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/flutter-packager-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/network-toolbox-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/sys-ai-monitor-src/src/**/*.test.ts",
        "plugin-sdk/market/packages/local-search-src/src/**/*.test.ts",
        /**
         * 插件是纯 JS（无构建步骤），纯逻辑放在 `js/lib/` 并用普通 ESM 导入，
         * 因此可以一并纳入 vitest —— 折叠 / 差异 / 转换这些算法不测就是盲写。
         * `__tests__/` 不会被打进插件 zip（见 scripts/make_demo_market.py）。
         */
        "plugin-sdk/market/packages/*-src/__tests__/*.test.js",
      ],
      /**
       * 不开 `globals`：`describe` / `it` / `expect` 一律显式 import。
       * 开了的话 tsconfig 要补 `types`、eslint 要放行这几个未定义标识符 ——
       * 为一个便利引入两处配置，不划算。
       */
      globals: false,
    },
  }),
);
