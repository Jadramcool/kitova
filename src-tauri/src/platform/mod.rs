//! 平台相关能力（Win32 等）。
//!
//! 与 `core/` 一样保持"薄而纯"：只暴露最小必要的系统调用，
//! 上层（toolbox / capability）在其上做业务逻辑。

pub mod clipboard;
pub mod glow;
pub mod win32;
