//! 编码：文本 → 二维码矩阵。
//!
//! 只做三件事，且都围绕 `qrcode` crate：
//!
//! 1. **选版本与容错**：自动模式下按 `docs/modules/qrcode.md` 设计文档的贪心策略（不升版本
//!    的前提下尽量拿高容错；带 Logo 优先 H，装不下再依次降级），手动模式下固定档位；
//! 2. **算统计**：`used_bits` 用 `optimize::{Parser, Optimizer, total_encoded_len}`
//!    算真实编码位数（数字/字母数字内容会被自动切到更省位数的模式，不能用字节数估），
//!    `capacity_bits` 用 `Bits::new(version).max_len(ecc)`；
//! 3. **打包矩阵**：按设计文档的位序（行优先、MSB first、1=深色、不含 quiet zone）。
//!
//! 超限判定只有一个来源：`qrcode` 返回 `DataTooLong`。容量表只用于展示与错误文案，
//! 不参与「能不能装下」的判断 —— 这也正是纯数字长串不会被误报超限的原因。

use qrcode::bits::Bits;
use qrcode::optimize::{total_encoded_len, Parser};
use qrcode::{QrCode, Version};

use super::{byte_capacity, EcChoice, EcLevel, EncodeOptions, Encoded, QrError};

/// 带 Logo 时的降级顺序：H → Q → M → L
const WITH_LOGO_ORDER: [EcLevel; 4] = [EcLevel::H, EcLevel::Q, EcLevel::M, EcLevel::L];

/// 不带 Logo 时的降级顺序：Q → M → L（自动模式还要比较 Q/M 的版本，见 [`auto_without_logo`]）
const WITHOUT_LOGO_ORDER: [EcLevel; 3] = [EcLevel::Q, EcLevel::M, EcLevel::L];

/// 编码结果及其容量统计、警告信息。
struct Built {
    code: QrCode,
    version: u8,
    level: EcLevel,
    used_bits: usize,
    capacity_bits: usize,
    warnings: Vec<String>,
}

/// 把文本编码成二维码矩阵。
///
/// - `text` 为空 → [`QrError::Empty`]；
/// - `opts.version` 为 `Some(v)` 时按该版本编码（装不下报 [`QrError::ContentTooLong`]，
///   并给出能装下该内容的最小版本）；
/// - `opts.ecc` 为 [`EcChoice::Auto`] 时按设计文档 选容错，`Encoded::auto_ecc` 为 `true`。
pub fn encode(text: &str, opts: &EncodeOptions) -> Result<Encoded, QrError> {
    if text.is_empty() {
        return Err(QrError::Empty);
    }
    let data = text.as_bytes();
    let auto_ecc = matches!(opts.ecc, EcChoice::Auto);

    let built = match opts.version {
        Some(version) => encode_locked(data, version, opts)?,
        None => encode_auto(data, opts)?,
    };

    let Built {
        code,
        version,
        level,
        used_bits,
        capacity_bits,
        warnings,
    } = built;

    Ok(Encoded {
        version,
        ecc: level,
        size: code.width(),
        modules: pack_modules(&code),
        used_bits,
        capacity_bits,
        used_bytes: text.len(),
        byte_capacity: byte_capacity(version, level).unwrap_or(0),
        auto_ecc,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// 版本选择
// ---------------------------------------------------------------------------

/// 自动选最小版本。
fn encode_auto(data: &[u8], opts: &EncodeOptions) -> Result<Built, QrError> {
    match opts.ecc {
        EcChoice::Fixed(level) => {
            build_smallest(data, level).ok_or_else(|| too_long(data, level, None))
        }
        EcChoice::Auto if opts.has_logo => auto_with_logo(data),
        EcChoice::Auto => auto_without_logo(data),
    }
}

/// 带 Logo：H → Q → M → L，第一次成功即采用；降级时补一条中文警告。
fn auto_with_logo(data: &[u8]) -> Result<Built, QrError> {
    for level in WITH_LOGO_ORDER {
        if let Some(mut built) = build_smallest(data, level) {
            if level != EcLevel::H {
                built.warnings.push(format!(
                    "带 Logo 时建议使用 H 级容错，但内容超出 H 级容量，已自动降为 {} 级",
                    level.as_str()
                ));
            }
            return Ok(built);
        }
    }
    Err(too_long(data, EcLevel::L, None))
}

/// 不带 Logo：比较 Q 与 M 的最小版本 —— 版本相同取 Q，Q 会顶大版本则取 M；
/// Q 装不下退 M，M 再装不下才退 L（设计文档）。
fn auto_without_logo(data: &[u8]) -> Result<Built, QrError> {
    let q = build_smallest(data, EcLevel::Q);
    let m = build_smallest(data, EcLevel::M);

    match (q, m) {
        (Some(q), Some(m)) => {
            if q.version == m.version {
                // 不升版本就拿到了更高容错
                Ok(q)
            } else {
                let mut m = m;
                m.warnings.push(format!(
                    "Q 级需要 V{}，M 级只需 V{}；为保持较小尺寸，容错已自动降为 M 级",
                    q.version, m.version
                ));
                Ok(m)
            }
        }
        // M 的容量永远不小于 Q，故 (Some(q), None) 理论上不会出现；保守保留 Q 而不是报错。
        (Some(q), None) => Ok(q),
        (None, Some(mut m)) => {
            m.warnings
                .push("内容超出 Q 级容量，容错已自动降为 M 级".to_string());
            Ok(m)
        }
        (None, None) => {
            let Some(mut l) = build_smallest(data, EcLevel::L) else {
                return Err(too_long(data, EcLevel::L, None));
            };
            l.warnings
                .push("内容超出 M 级容量，容错已自动降为 L 级".to_string());
            Ok(l)
        }
    }
}

/// 版本锁定：在该版本内选容错（自动）或直接用指定档位（手动）。
fn encode_locked(data: &[u8], version: u8, opts: &EncodeOptions) -> Result<Built, QrError> {
    if !(1..=40).contains(&version) {
        return Err(QrError::InvalidVersion(version));
    }

    let mut built = match opts.ecc {
        EcChoice::Fixed(level) => build_with_version(data, version, level)
            .ok_or_else(|| too_long(data, level, Some(version)))?,
        EcChoice::Auto => {
            let preferred = if opts.has_logo {
                EcLevel::H
            } else {
                EcLevel::Q
            };
            let order: &[EcLevel] = if opts.has_logo {
                &WITH_LOGO_ORDER
            } else {
                &WITHOUT_LOGO_ORDER
            };
            let mut chosen = None;
            for &level in order {
                if let Some(candidate) = build_with_version(data, version, level) {
                    chosen = Some(candidate);
                    break;
                }
            }
            let Some(candidate) = chosen else {
                // 锁定版本下连 L 都装不下：报错时用 L 的容量做参考
                return Err(too_long(data, EcLevel::L, Some(version)));
            };
            if candidate.level != preferred {
                let mut candidate = candidate;
                candidate.warnings.push(format!(
                    "锁定版本 V{version} 下 {} 级容量不足，容错已降为 {} 级",
                    preferred.as_str(),
                    candidate.level.as_str()
                ));
                candidate
            } else {
                candidate
            }
        }
    };

    built.warnings.insert(
        0,
        format!("已锁定版本 V{version}，编码器按该版本的容量校验"),
    );
    Ok(built)
}

// ---------------------------------------------------------------------------
// 构码
// ---------------------------------------------------------------------------

/// 自动选最小版本，构造指定容错的码。
fn build_smallest(data: &[u8], level: EcLevel) -> Option<Built> {
    let code = QrCode::with_error_correction_level(data, level.to_qrcode()).ok()?;
    let version = normal_version(code.version()).ok()?;
    let qr_version = Version::Normal(i16::from(version));
    Some(Built {
        used_bits: used_bits(data, qr_version),
        capacity_bits: capacity_bits(qr_version, level).ok()?,
        code,
        version,
        level,
        warnings: Vec::new(),
    })
}

/// 在指定版本上构造码；装不下（或版本/容错组合非法）返回 `None`。
fn build_with_version(data: &[u8], version: u8, level: EcLevel) -> Option<Built> {
    let qr_version = Version::Normal(i16::from(version));
    let code = QrCode::with_version(data, qr_version, level.to_qrcode()).ok()?;
    Some(Built {
        used_bits: used_bits(data, qr_version),
        capacity_bits: capacity_bits(qr_version, level).ok()?,
        code,
        version,
        level,
        warnings: Vec::new(),
    })
}

/// 构造超限错误：算出「装得下的最小版本」，并给出参考容量。
fn too_long(data: &[u8], level: EcLevel, locked: Option<u8>) -> QrError {
    let byte_capacity = match locked {
        Some(version) => byte_capacity(version, level).unwrap_or(0),
        None => byte_capacity(40, level).unwrap_or(0),
    };
    QrError::ContentTooLong {
        required_version: minimal_version(data, level),
        byte_capacity,
    }
}

/// 能装下该内容的最小版本；V40 都装不下返回 `None`。
///
/// 只在错误路径上调用：最多 40 次「尝试构码」，失败的那几次在 terminator 处就返回，
/// 不会真的去画矩阵。
fn minimal_version(data: &[u8], level: EcLevel) -> Option<u8> {
    (1..=40u8).find(|&version| build_with_version(data, version, level).is_some())
}

// ---------------------------------------------------------------------------
// 容量与位打包
// ---------------------------------------------------------------------------

/// 实际编码数据位数（模式指示符 + 长度字段 + 数据位，不含 terminator / padding）。
fn used_bits(data: &[u8], version: Version) -> usize {
    let segments: Vec<_> = Parser::new(data).optimize(version).collect();
    total_encoded_len(&segments, version)
}

/// 该版本/容错的数据位容量（ISO/IEC 18004 DATA_LENGTHS）。
fn capacity_bits(version: Version, level: EcLevel) -> Result<usize, QrError> {
    Bits::new(version)
        .max_len(level.to_qrcode())
        .map_err(|e| QrError::Encode(e.to_string()))
}

/// 把 [`qrcode::QrCode`] 的模块矩阵按设计文档 位打包。
///
/// bit index = `y * size + x`（`to_colors()` 本身就是行优先），字节内 MSB first，
/// `1` = 深色。`width()` 已不含 quiet zone，因此打包结果也不含。
fn pack_modules(code: &QrCode) -> Vec<u8> {
    let colors = code.to_colors();
    let mut modules = vec![0u8; colors.len().div_ceil(8)];
    for (index, color) in colors.iter().enumerate() {
        if *color == qrcode::Color::Dark {
            modules[index / 8] |= 0x80 >> (index % 8);
        }
    }
    modules
}

/// `qrcode::Version` → 1..=40 的普通版本号；Micro 版本在本模块不可能出现。
fn normal_version(version: Version) -> Result<u8, QrError> {
    match version {
        Version::Normal(raw) => {
            let version =
                u8::try_from(raw).map_err(|_| QrError::Encode(format!("非法版本 {raw}")))?;
            if (1..=40).contains(&version) {
                Ok(version)
            } else {
                Err(QrError::InvalidVersion(version))
            }
        }
        Version::Micro(raw) => Err(QrError::Encode(format!("不支持 Micro QR 版本 {raw}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto(has_logo: bool, version: Option<u8>) -> EncodeOptions {
        EncodeOptions {
            ecc: EcChoice::Auto,
            has_logo,
            version,
        }
    }

    fn fixed(level: EcLevel, version: Option<u8>) -> EncodeOptions {
        EncodeOptions {
            ecc: EcChoice::Fixed(level),
            has_logo: false,
            version,
        }
    }

    /// 从位打包矩阵里读第 `index` 个模块
    fn bit_at(modules: &[u8], index: usize) -> bool {
        modules[index / 8] & (0x80 >> (index % 8)) != 0
    }

    // ---------- 基本行为 ----------

    #[test]
    fn empty_text_is_rejected() {
        assert!(matches!(
            encode("", &auto(false, None)),
            Err(QrError::Empty)
        ));
        // 纯空白不算空：它是一段合法的载荷
        assert!(encode(" ", &auto(false, None)).is_ok());
    }

    #[test]
    fn chinese_and_emoji_roundtrip_metadata() {
        let text = "你好，Kitova 🎉";
        let encoded = encode(text, &auto(false, None)).expect("中文/emoji 应能编码");
        assert_eq!(encoded.used_bytes, text.len(), "used_bytes 是 UTF-8 字节数");
        assert_eq!(encoded.size, 17 + 4 * usize::from(encoded.version));
        assert!(encoded.used_bits <= encoded.capacity_bits);
        assert_eq!(
            encoded.modules.len(),
            (encoded.size * encoded.size).div_ceil(8)
        );
        assert!(encoded.auto_ecc);
        // 品牌缩短后这组中文 / emoji 载荷仍能在同一版本内使用 Q 级，不需要降级。
        assert_eq!(encoded.ecc, EcLevel::Q);
        assert!(encoded.warnings.is_empty(), "{:?}", encoded.warnings);
    }

    #[test]
    fn version_and_size_follow_the_documented_formula() {
        for version in 1..=40u8 {
            let encoded = encode("A", &fixed(EcLevel::L, Some(version))).expect("单字符应能装下");
            assert_eq!(encoded.version, version);
            assert_eq!(encoded.size, 17 + 4 * usize::from(version));
            assert_eq!(
                encoded.modules.len(),
                (encoded.size * encoded.size).div_ceil(8)
            );
            assert_eq!(
                encoded.byte_capacity,
                byte_capacity(version, EcLevel::L).unwrap()
            );
        }
    }

    #[test]
    fn locked_version_is_honored_even_when_oversized() {
        let encoded = encode("hello", &fixed(EcLevel::M, Some(10))).expect("应能装下");
        assert_eq!(encoded.version, 10);
        assert_eq!(encoded.size, 57);
        assert_eq!(encoded.warnings.len(), 1);
        assert!(
            encoded.warnings[0].contains("锁定版本 V10"),
            "{:?}",
            encoded.warnings
        );
        assert!(!encoded.auto_ecc);
    }

    #[test]
    fn invalid_locked_version_is_reported() {
        for version in [0u8, 41, 200] {
            match encode("hello", &fixed(EcLevel::M, Some(version))) {
                Err(QrError::InvalidVersion(got)) => assert_eq!(got, version),
                other => panic!("版本 {version} 应报 InvalidVersion，实际 {other:?}"),
            }
        }
    }

    #[test]
    fn too_long_reports_required_version_and_capacity() {
        // 100 字节在 M 级：V5-M=84 装不下、V6-M=106 装得下
        let text = "a".repeat(100);
        match encode(&text, &fixed(EcLevel::M, Some(1))) {
            Err(QrError::ContentTooLong {
                required_version,
                byte_capacity: capacity,
            }) => {
                assert_eq!(required_version, Some(6));
                assert_eq!(capacity, 14, "V1-M 的 Byte 模式上限");
            }
            other => panic!("应报 ContentTooLong，实际 {other:?}"),
        }
    }

    // ---------- 容量边界 ----------

    #[test]
    fn v40_l_accepts_2953_bytes_and_rejects_2954() {
        let ok = "a".repeat(2953);
        let encoded = encode(&ok, &fixed(EcLevel::L, None)).expect("2953 字节应能装进 V40-L");
        assert_eq!(encoded.version, 40);
        assert_eq!(encoded.size, 177);
        assert_eq!(encoded.used_bytes, 2953);
        assert_eq!(encoded.byte_capacity, 2953);
        assert!(encoded.used_bits <= encoded.capacity_bits);

        let too_long = "a".repeat(2954);
        match encode(&too_long, &fixed(EcLevel::L, None)) {
            Err(QrError::ContentTooLong {
                required_version,
                byte_capacity: capacity,
            }) => {
                assert_eq!(required_version, None, "V40-L 都装不下时没有最小版本");
                assert_eq!(capacity, 2953);
            }
            other => panic!("2954 字节应超限，实际 {other:?}"),
        }
    }

    #[test]
    fn long_numeric_content_is_not_falsely_reported_as_too_long() {
        // 数字模式 V40-L 上限正好 7089 位：used_bytes 远大于 byte_capacity，但不应误报
        let digits = "1".repeat(7089);
        let encoded = encode(&digits, &fixed(EcLevel::L, None)).expect("7089 位纯数字应能编码");
        assert_eq!(encoded.version, 40);
        assert_eq!(encoded.used_bytes, 7089);
        assert!(
            encoded.used_bytes > encoded.byte_capacity,
            "纯数字内容应触发「实际容量大于 Byte 模式估算」的展示分支"
        );
        assert_eq!(
            encoded.used_bits, encoded.capacity_bits,
            "7089 位正好填满 V40-L"
        );

        assert!(
            encode(&"1".repeat(7090), &fixed(EcLevel::L, None)).is_err(),
            "7090 位应超限"
        );
    }

    // ---------- 自动容错 ----------

    #[test]
    fn auto_prefers_q_when_versions_match() {
        let encoded = encode("https://example.com", &auto(false, None)).unwrap();
        assert_eq!(encoded.ecc, EcLevel::Q);
        assert!(encoded.warnings.is_empty(), "{:?}", encoded.warnings);
        assert!(encoded.auto_ecc);
    }

    #[test]
    fn auto_falls_back_to_m_when_q_bumps_the_version() {
        let text = "a".repeat(40);
        let encoded = encode(&text, &auto(false, None)).unwrap();
        assert_eq!(encoded.ecc, EcLevel::M);
        assert!(
            encoded.warnings.iter().any(|w| w.contains("降为 M")),
            "{:?}",
            encoded.warnings
        );
    }

    #[test]
    fn auto_uses_h_when_a_logo_is_present() {
        let encoded = encode("https://example.com", &auto(true, None)).unwrap();
        assert_eq!(encoded.ecc, EcLevel::H);
        assert!(encoded.warnings.is_empty(), "{:?}", encoded.warnings);
    }

    #[test]
    fn auto_logo_degrades_with_a_warning_when_h_overflows() {
        // H 级 V40 上限 1273 字节：1400 字节装不下，Q 级 1663 字节可以
        let text = "a".repeat(1400);
        let encoded = encode(&text, &auto(true, None)).unwrap();
        assert_eq!(encoded.ecc, EcLevel::Q);
        assert!(
            encoded.warnings.iter().any(|w| w.contains("H 级")),
            "{:?}",
            encoded.warnings
        );
    }

    #[test]
    fn auto_without_logo_degrades_all_the_way_to_l() {
        // > V40-M（2331）但 ≤ V40-L（2953）
        let text = "a".repeat(2500);
        let encoded = encode(&text, &auto(false, None)).unwrap();
        assert_eq!(encoded.ecc, EcLevel::L);
        assert!(
            encoded.warnings.iter().any(|w| w.contains("降为 L")),
            "{:?}",
            encoded.warnings
        );
    }

    // ---------- 矩阵与位打包 ----------

    #[test]
    fn matrix_starts_at_module_zero_without_quiet_zone() {
        let encoded = encode("https://example.com", &auto(false, None)).unwrap();
        // 左上定位图案的顶边是 7 个连续深色模块；若矩阵含 quiet zone，这里会先是 4 个浅色
        for x in 0..7 {
            assert!(bit_at(&encoded.modules, x), "第 {x} 个模块应为深色");
        }
        // 顶边第 8 个模块是分隔符（浅色）
        assert!(!bit_at(&encoded.modules, 7), "定位图案右侧应是浅色分隔符");
    }

    #[test]
    fn packed_bits_match_qrcode_matrix() {
        let built = build_smallest(b"https://example.com", EcLevel::Q).unwrap();
        let packed = pack_modules(&built.code);
        let colors = built.code.to_colors();
        assert_eq!(packed.len(), colors.len().div_ceil(8));
        for (index, color) in colors.iter().enumerate() {
            assert_eq!(
                bit_at(&packed, index),
                matches!(color, qrcode::Color::Dark),
                "第 {index} 个模块的位序不一致"
            );
        }
    }

    #[test]
    fn packing_roundtrips_through_unpacking() {
        let encoded = encode("你好 Kitova", &auto(true, None)).unwrap();
        let size = encoded.size;
        let mut matrix = vec![vec![false; size]; size];
        for (y, row) in matrix.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                *cell = bit_at(&encoded.modules, y * size + x);
            }
        }
        // 反向打包必须得到同一份字节
        let mut repacked = vec![0u8; encoded.modules.len()];
        for (y, row) in matrix.iter().enumerate() {
            for (x, dark) in row.iter().enumerate() {
                if *dark {
                    let index = y * size + x;
                    repacked[index / 8] |= 0x80 >> (index % 8);
                }
            }
        }
        assert_eq!(repacked, encoded.modules);
    }

    // ---------- used_bits 与容量一致性 ----------

    #[test]
    fn used_bits_counts_mode_and_length_fields() {
        // V1 数字模式：4 位模式 + 10 位长度 + 4 位数据 = 18
        assert_eq!(used_bits(b"1", Version::Normal(1)), 18);
        // V1 字节模式：4 位模式 + 8 位长度 + 8 位数据 = 20
        assert_eq!(used_bits(b"a", Version::Normal(1)), 20);
        // V10 起 Byte 模式长度字段变 16 位：4 + 16 + 8 = 28
        assert_eq!(used_bits(b"a", Version::Normal(10)), 28);
    }

    #[test]
    fn capacity_bits_matches_iso_data_lengths() {
        // V1-L 152 / V1-M 128 / V1-Q 104 / V1-H 72（ISO/IEC 18004 Table 7）
        for (level, expected) in [
            (EcLevel::L, 152usize),
            (EcLevel::M, 128),
            (EcLevel::Q, 104),
            (EcLevel::H, 72),
        ] {
            assert_eq!(capacity_bits(Version::Normal(1), level).unwrap(), expected);
        }
        assert_eq!(
            capacity_bits(Version::Normal(40), EcLevel::L).unwrap(),
            23_648
        );
    }

    /// 随机样本：`used_bits ≤ capacity_bits` 必须与「编码成功」严格一致。
    #[test]
    fn used_bits_agrees_with_encode_success_on_random_samples() {
        let alphabet: Vec<char> = "0123456789abcXYZ -_.:/你好码🎉".chars().collect();
        let mut seed = 0x5151_2026_1028_u64;
        let next = |seed: &mut u64| {
            *seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (*seed >> 33) as usize
        };

        for _ in 0..200 {
            let len = next(&mut seed) % 200 + 1;
            let text: String = (0..len)
                .map(|_| alphabet[next(&mut seed) % alphabet.len()])
                .collect();
            let data = text.as_bytes();

            for level in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H] {
                let fits = (1..=40u8).any(|version| {
                    let qr_version = Version::Normal(i16::from(version));
                    used_bits(data, qr_version)
                        <= capacity_bits(qr_version, level).expect("容量表应完整")
                });

                let result = encode(&text, &fixed(level, None));
                assert_eq!(
                    result.is_ok(),
                    fits,
                    "内容 {} 字节 / {} 级：used_bits 与编码结果不一致",
                    data.len(),
                    level.as_str()
                );

                if let Ok(encoded) = result {
                    assert!(encoded.used_bits <= encoded.capacity_bits);
                    assert_eq!(encoded.ecc, level);
                    assert_eq!(
                        encoded.capacity_bits,
                        capacity_bits(Version::Normal(i16::from(encoded.version)), level).unwrap()
                    );
                    assert_eq!(
                        encoded.byte_capacity,
                        byte_capacity(encoded.version, level).unwrap()
                    );
                }
            }
        }
    }
}
