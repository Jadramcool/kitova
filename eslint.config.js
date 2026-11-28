// ESLint 扁平配置（ESLint 9/10）
// 规则集：Vue 3 essential + TypeScript recommended；格式类规则交给 Prettier。
import pluginVue from "eslint-plugin-vue";
import { withVueTs, vueTsConfigs } from "@vue/eslint-config-typescript";
import skipFormatting from "@vue/eslint-config-prettier/skip-formatting";

export default withVueTs(
  {
    name: "kitova/ignores",
    // plugin-sdk 大多数内容不带构建步骤，但插件纯逻辑层（js/lib）与单元测试
    // 是纯 ESM，风险与 src 同级 —— 之前整包忽略等于盲写。
    // 全局 ignores 不支持否定模式，所以这里反过来只列「确实不该 lint」的部分：
    // UI 层依赖宿主注入的 invoke、示例是模板，新增插件则自动纳入。
    ignores: [
      "dist/**",
      "node_modules/**",
      "target/**",
      "src-tauri/**",
      "scripts/**",
      "plugin-sdk/**/target/**",
      "plugin-sdk/market/packages/*-src/dist/**",
      "plugin-sdk/market/packages/qrcode-src/**",
      "plugin-sdk/examples/**",
      "plugin-sdk/market/packages/*-src/js/app.js",
      "plugin-sdk/market/packages/*-src/js/ui/**",
    ],
  },
  pluginVue.configs["flat/essential"],
  vueTsConfigs.recommended,
  skipFormatting,
  {
    name: "kitova/rules",
    rules: {
      // 组件名允许单词（App.vue / MarketView.vue 等已是多词，此处为将来放宽）
      "vue/multi-word-component-names": "off",
      // 未使用变量以下划线开头可忽略
      "@typescript-eslint/no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", varsIgnorePattern: "^_" },
      ],
    },
  },
);
