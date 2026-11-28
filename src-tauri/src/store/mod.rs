//! 用户状态存储：宿主把「用户的选择」落盘的地方。
//!
//! 这里只放**数据 + 文件读写**，不含业务逻辑，也不依赖任何上层模块 ——
//! 因此它处在依赖图的最底层，谁都可以用它。
//!
//! 存在的理由（架构）：`config.json` 的读写原先寄生在 `market.rs` 里，
//! 而热键服务要读配置 → `service → market`，市场安装完又要重注册热键
//! → `market → service`，形成环。把「用户状态」抽成独立叶子模块后，
//! 两边都只依赖它，环自然消失。同理，工具箱偏好原先放在 `dashboard/prefs.rs`，
//! 而注册表刷新要读它 → `registry → dashboard`，偏好开关又要回写注册表
//! → `dashboard → registry`，也是环。
//!
//! 落盘位置：`%APPDATA%\app.kitova.desktop\`
//! - `config.json`  宿主配置（市场源、面板热键）
//! - `toolbox.json` 哪些功能被移出工具箱
//! - `launcher-apps.json` 开始菜单应用索引
//! - `launcher.json` 应用固定与最近使用状态

pub mod atomic;
pub mod clipboard;
pub mod config;
pub mod plugin_state;
pub mod toolbox;

pub use config::HostConfig;
pub use toolbox::ToolboxPrefs;
