import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config";

/**
 * 插件测试配置。
 *
 * 为什么和主程序分开：插件是独立发布单元，插件测试失败不应让宿主检查变红。
 * 两份配置都复用 Vite 的 `define`（`__APP_VERSION__` 等构建期常量）。
 */
export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      environment: "happy-dom",
      include: [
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
      globals: false,
    },
  }),
);
