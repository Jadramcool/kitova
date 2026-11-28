//! 领域层：纯逻辑，**不依赖 Tauri 运行时**，便于单元测试。
//!
//! 依赖方向约定：`core` 是叶子模块，不得引用 `tauri` 或任何上层模块。

pub mod feature;
pub mod permission;
pub mod plugin;
pub mod quick_input;
