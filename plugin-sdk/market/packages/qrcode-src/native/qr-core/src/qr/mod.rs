//! 二维码引擎的公共类型、容量表与子模块声明。
//!
//! 三层职责严格分开：
//!
//! - [`encode`]：文本 → 矩阵（自动容错、版本选择/锁定、容量统计、位打包）；
//! - [`decode`]：图片字节 → 文本（预处理变体、单图多码、失败分类）；
//! - 本文件：两者共享的类型 / 错误 / 容量表，以及 [`EcLevel`] 与 `qrcode` crate
//!   枚举之间的互转。
//!
//! 依赖边界：只依赖外部 crate（`qrcode` / `rqrr` / `image`），**不依赖 tauri，也不
//! 依赖任何上层模块**（与 `core::feature` 等叶子模块同一约定），因此全部逻辑都能用
//! `cargo test` 直接覆盖，不需要起窗口。
//!
//! 与设计文档的对应关系：矩阵位打包约定见 `docs/modules/qrcode.md` 设计文档，自动容错策略见
//! 设计文档，解码流水线与失败分类见设计文档。

pub mod decode;
pub mod encode;

pub use decode::decode_bytes;
pub use encode::encode;

/// 容错等级（ISO/IEC 18004 的 L / M / Q / H）。
///
/// 序列化成单字母字符串（`"L"` / `"M"` / `"Q"` / `"H"`），与前端 `types/qrcode.ts`
/// 的 `Ecc` 联合类型一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EcLevel {
    L,
    M,
    Q,
    H,
}

impl EcLevel {
    /// 单字母名字。与 [`EcLevel::parse`] 互逆。
    pub fn as_str(&self) -> &'static str {
        match self {
            EcLevel::L => "L",
            EcLevel::M => "M",
            EcLevel::Q => "Q",
            EcLevel::H => "H",
        }
    }

    /// 解析单字母名字（大小写不敏感，允许首尾空白）。
    ///
    /// 返回 `None` 而不是默认值：调用方需要自己决定「未知值」是报错还是降级，
    /// 静默回落到某个等级会让用户在不知道的情况下得到更弱的码。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "L" | "l" => Some(EcLevel::L),
            "M" | "m" => Some(EcLevel::M),
            "Q" | "q" => Some(EcLevel::Q),
            "H" | "h" => Some(EcLevel::H),
            _ => None,
        }
    }

    /// 转为 `qrcode` crate 的枚举（内部实现细节，不对外暴露）。
    pub(crate) fn to_qrcode(self) -> qrcode::EcLevel {
        match self {
            EcLevel::L => qrcode::EcLevel::L,
            EcLevel::M => qrcode::EcLevel::M,
            EcLevel::Q => qrcode::EcLevel::Q,
            EcLevel::H => qrcode::EcLevel::H,
        }
    }

    /// 在容量表每行 `[L, M, Q, H]` 里的列下标。
    pub(crate) fn index(self) -> usize {
        match self {
            EcLevel::L => 0,
            EcLevel::M => 1,
            EcLevel::Q => 2,
            EcLevel::H => 3,
        }
    }
}

/// 容错选择方式：自动（按设计文档 策略）或固定某一档。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcChoice {
    Auto,
    Fixed(EcLevel),
}

/// 编码选项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodeOptions {
    /// 容错选择
    pub ecc: EcChoice,
    /// 是否带 Logo —— 只影响自动容错的偏好（带 Logo 优先 H）
    pub has_logo: bool,
    /// 版本锁定（1..=40）；`None` 表示自动选最小版本
    pub version: Option<u8>,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            ecc: EcChoice::Auto,
            has_logo: false,
            version: None,
        }
    }
}

/// 一次成功的编码结果。
///
/// `modules` 是**位打包**后的矩阵：`size × size` 个模块，行优先，
/// bit index = `y * size + x`，字节内 MSB first，`1` = 深色，不含 quiet zone。
/// 前端按设计文档 解包后即可渲染。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Encoded {
    /// 实际使用的版本（1..=40）
    pub version: u8,
    /// 实际使用的容错等级
    pub ecc: EcLevel,
    /// 模块数/边（21..=177），不含 quiet zone
    pub size: usize,
    /// 位打包矩阵，长度 = `ceil(size² / 8)`
    pub modules: Vec<u8>,
    /// 实际编码数据位数（不含 terminator / padding）
    pub used_bits: usize,
    /// 该版本/容错的数据位容量（ISO/IEC 18004 DATA_LENGTHS）
    pub capacity_bits: usize,
    /// 载荷的 UTF-8 字节数（展示用）
    pub used_bytes: usize,
    /// Byte 模式上限（展示用）
    pub byte_capacity: usize,
    /// 是否由「自动容错」选出（`EncodeOptions::ecc == Auto`）
    pub auto_ecc: bool,
    /// 可读中文警告（自动降级、版本锁定等）
    pub warnings: Vec<String>,
}

/// 编码错误。
#[derive(Debug)]
pub enum QrError {
    /// 内容为空
    Empty,
    /// 内容超出容量。`required_version` 是能装下该内容的最小版本（连 V40 都装不下时为 `None`）
    ContentTooLong {
        required_version: Option<u8>,
        byte_capacity: usize,
    },
    /// 版本号超出 1..=40
    InvalidVersion(u8),
    /// 其他编码错误（理论上不应发生）
    Encode(String),
}

impl std::fmt::Display for QrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QrError::Empty => f.write_str("内容为空，请先填写要写入二维码的内容"),
            QrError::ContentTooLong {
                required_version: Some(version),
                byte_capacity,
            } => write!(
                f,
                "内容超出当前容错容量（Byte 模式上限 {byte_capacity} 字节）；至少需要 V{version}，\
                 可以降低容错、缩短内容，或拆成多个码"
            ),
            QrError::ContentTooLong {
                required_version: None,
                byte_capacity,
            } => write!(
                f,
                "内容超出二维码最大容量（Byte 模式上限 {byte_capacity} 字节）；请缩短内容或拆成多个码"
            ),
            QrError::InvalidVersion(version) => {
                write!(f, "版本号 {version} 非法（应在 1..=40 之间）")
            }
            QrError::Encode(detail) => write!(f, "编码失败：{detail}"),
        }
    }
}

impl std::error::Error for QrError {}

/// 解码资源上限。
///
/// 默认值对应 设计文档：20MB 文件、50MP 像素、20000 边长。命令层会先用同一份默认值做
/// 文件级预检，再交给 [`decode_bytes`] 做内容级校验。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeLimits {
    /// 文件字节上限
    pub max_bytes: usize,
    /// 像素总数上限
    pub max_pixels: u64,
    /// 单边像素上限
    pub max_edge: u32,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_bytes: 20 * 1024 * 1024,
            max_pixels: 50_000_000,
            max_edge: 20_000,
        }
    }
}

/// 一个成功识别出的二维码。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecodeResult {
    /// 解码出的文本（原样，不做任何解析）
    pub text: String,
    /// 版本（1..=40）；第三方解码器给不出时为 `None`
    pub version: Option<u8>,
    /// 容错等级的单字母名字（`"L"` / `"M"` / `"Q"` / `"H"`）
    pub ecc: Option<String>,
    /// 四个角点（顺序：左上、右上、右下、左下），坐标系为「命中该结果的那次预处理」的图像坐标
    pub bounds: Option<[[f64; 2]; 4]>,
}

/// 解码失败分类（设计文档）。`code` 是稳定的机器可读码，`message` 是给用户看的文案。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecodeFailure {
    /// no_code / decode_failed / too_small / too_large / unsupported / corrupt / internal
    pub code: String,
    /// 中文主文案
    pub message: String,
    /// 技术细节（折叠区展示），可能为空
    pub detail: Option<String>,
}

/// 一次解码的完整响应。
///
/// 图片级失败也返回 `Ok`（本结构），只有参数非法 / IO 失败才由命令层返回 `Err`，
/// 这样前端能统一按 `failure.code` 展示分类文案。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecodeResponse {
    /// 识别结果（同图按 text 去重，保持检测顺序）
    pub results: Vec<DecodeResult>,
    /// 实际尝试过的预处理变体数
    pub attempts: u8,
    /// 耗时（毫秒）
    pub duration_ms: u64,
    /// 无结果时的失败分类；有结果时为 `None`
    pub failure: Option<DecodeFailure>,
}

/// ISO/IEC 18004 **Byte 模式**容量表（单位：字节）。
///
/// 行 = 版本 1..=40，列 = `[L, M, Q, H]`。与 `qrcode` crate 的 `DATA_LENGTHS`
/// （数据位数）严格同源：
///
/// ```text
/// capacity = floor((data_bits - 4（模式指示符） - length_bits（8 或 16）) / 8)
/// ```
///
/// 单测会逐项核对这张表与 `DATA_LENGTHS` 的换算结果，防止手抄错一位；这张表只用于
/// **展示**（容量条），真正的超限判定永远以编码器返回的 `DataTooLong` 为准 ——
/// 纯数字/字母数字内容走更省位数的模式，实际容量远大于 Byte 模式估算。
pub const BYTE_CAPACITY: [[u16; 4]; 40] = [
    [17, 14, 11, 7],          // V1
    [32, 26, 20, 14],         // V2
    [53, 42, 32, 24],         // V3
    [78, 62, 46, 34],         // V4
    [106, 84, 60, 44],        // V5
    [134, 106, 74, 58],       // V6
    [154, 122, 86, 64],       // V7
    [192, 152, 108, 84],      // V8
    [230, 180, 130, 98],      // V9
    [271, 213, 151, 119],     // V10
    [321, 251, 177, 137],     // V11
    [367, 287, 203, 155],     // V12
    [425, 331, 241, 177],     // V13
    [458, 362, 258, 194],     // V14
    [520, 412, 292, 220],     // V15
    [586, 450, 322, 250],     // V16
    [644, 504, 364, 280],     // V17
    [718, 560, 394, 310],     // V18
    [792, 624, 442, 338],     // V19
    [858, 666, 482, 382],     // V20
    [929, 711, 509, 403],     // V21
    [1003, 779, 565, 439],    // V22
    [1091, 857, 611, 461],    // V23
    [1171, 911, 661, 511],    // V24
    [1273, 997, 715, 535],    // V25
    [1367, 1059, 751, 593],   // V26
    [1465, 1125, 805, 625],   // V27
    [1528, 1190, 868, 658],   // V28
    [1628, 1264, 908, 698],   // V29
    [1732, 1370, 982, 742],   // V30
    [1840, 1452, 1030, 790],  // V31
    [1952, 1538, 1112, 842],  // V32
    [2068, 1628, 1168, 898],  // V33
    [2188, 1722, 1228, 958],  // V34
    [2303, 1809, 1283, 983],  // V35
    [2431, 1911, 1351, 1051], // V36
    [2563, 1989, 1423, 1093], // V37
    [2699, 2099, 1499, 1139], // V38
    [2809, 2213, 1579, 1219], // V39
    [2953, 2331, 1663, 1273], // V40
];

/// 查 Byte 模式容量（字节）。版本越界返回 `None`。
pub fn byte_capacity(version: u8, ecc: EcLevel) -> Option<usize> {
    let row = BYTE_CAPACITY.get(usize::from(version).checked_sub(1)?)?;
    Some(usize::from(row[ecc.index()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ec_level_roundtrips_through_str() {
        for level in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H] {
            assert_eq!(EcLevel::parse(level.as_str()), Some(level));
            assert_eq!(
                EcLevel::parse(&level.as_str().to_ascii_lowercase()),
                Some(level)
            );
        }
        assert_eq!(EcLevel::parse("auto"), None);
        assert_eq!(EcLevel::parse(""), None);
        assert_eq!(EcLevel::parse("X"), None);
    }

    /// 附录 B 的六个锚点 + 其余抽查
    #[test]
    fn byte_capacity_matches_annex_b() {
        let anchors = [
            (1u8, [17usize, 14, 11, 7]),
            (5, [106, 84, 60, 44]),
            (10, [271, 213, 151, 119]),
            (20, [858, 666, 482, 382]),
            (30, [1732, 1370, 982, 742]),
            (40, [2953, 2331, 1663, 1273]),
        ];
        for (version, expected) in anchors {
            for (level, want) in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H]
                .into_iter()
                .zip(expected)
            {
                assert_eq!(
                    byte_capacity(version, level),
                    Some(want),
                    "V{version}-{}",
                    level.as_str()
                );
            }
        }
        assert_eq!(byte_capacity(0, EcLevel::L), None);
        assert_eq!(byte_capacity(41, EcLevel::L), None);
    }

    /// 完整表逐项与 qrcode 的 DATA_LENGTHS 换算结果核对 —— 手抄错一位都会在这里爆。
    #[test]
    fn byte_capacity_table_matches_data_lengths() {
        for version in 1..=40u8 {
            let length_bits = if version <= 9 { 8 } else { 16 };
            for (column, level) in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H]
                .into_iter()
                .enumerate()
            {
                let data_bits =
                    qrcode::bits::Bits::new(qrcode::Version::Normal(i16::from(version)))
                        .max_len(level.to_qrcode())
                        .expect("容量表应覆盖全部版本与容错");
                let expected = (data_bits - 4 - length_bits) / 8;
                assert_eq!(
                    byte_capacity(version, level),
                    Some(expected),
                    "V{version}-{}（列 {column}）",
                    level.as_str()
                );
            }
        }
    }

    #[test]
    fn defaults_are_documented_values() {
        let limits = DecodeLimits::default();
        assert_eq!(limits.max_bytes, 20 * 1024 * 1024);
        assert_eq!(limits.max_pixels, 50_000_000);
        assert_eq!(limits.max_edge, 20_000);

        let options = EncodeOptions::default();
        assert_eq!(options.ecc, EcChoice::Auto);
        assert!(!options.has_logo);
        assert_eq!(options.version, None);
    }
}
