/// <reference types="vite/client" />

/**
 * 应用版本号，由 vite.config.ts 的 define 在构建期从 package.json 注入。
 * 单一来源：package.json 的 version 字段。
 */
declare const __APP_VERSION__: string;
