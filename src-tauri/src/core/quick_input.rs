//! 快捷面板输入类型。
//!
//! 这些值是插件清单、工具箱目录和运行时载荷共同使用的稳定契约。
//! 它们属于领域层，避免能力桥、插件目录和前端各自维护一套字符串。

use serde::{Deserialize, Serialize};

/// 用户可以粘贴进快捷面板、并显式交给插件的内容类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuickInputType {
    /// 普通文本。
    Text,
    /// 可被解析为 JSON 的文本；同时也会保留 `Text`。
    Json,
    /// 任意文件。多文件时按同一批处理。
    Files,
    /// 至少包含一个图片文件；图片同时在 `Files` 中可用。
    Images,
}

impl QuickInputType {
    pub const ALL: [QuickInputType; 4] = [
        QuickInputType::Text,
        QuickInputType::Json,
        QuickInputType::Files,
        QuickInputType::Images,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            QuickInputType::Text => "text",
            QuickInputType::Json => "json",
            QuickInputType::Files => "files",
            QuickInputType::Images => "images",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_input_types_roundtrip_through_manifest_json() {
        for kind in QuickInputType::ALL {
            let encoded = serde_json::to_string(&kind).unwrap();
            assert_eq!(encoded, format!("\"{}\"", kind.as_str()));
            assert_eq!(
                serde_json::from_str::<QuickInputType>(&encoded).unwrap(),
                kind
            );
        }
    }
}
