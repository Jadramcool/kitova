#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! 二进制入口：仅调用 lib 中的 `run()`。
//! 宿主组装逻辑见 `src/lib.rs`。

fn main() {
    kitova_lib::run();
}
