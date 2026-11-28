//! 解码：图片字节 → 文本。
//!
//! 流水线严格按 `docs/modules/qrcode.md` 设计文档：
//!
//! ```text
//! bytes
//!  ├─ 大小 / 格式 / 尺寸校验（too_large / unsupported / too_small）
//!  ├─ 解码为灰度图（GIF 取第一帧；>16MP 等比缩到 16MP）
//!  ├─ 依次尝试：原图 → 反色 → 短边<400 时 2× → 旋转 90/180/270 → >4MP 时 0.5×
//!  ├─ PreparedImage::prepare_from_greyscale + detect_grids + 每个 Grid decode
//!  ├─ 同图按 text 去重
//!  └─ 失败分类：no_code / decode_failed / internal（第三方 panic）
//! ```
//!
//! 两个刻意的选择：
//!
//! - 用 `prepare_from_greyscale` 而不是 `prepare(DynamicImage)`，把 `rqrr` 的
//!   `image` 版本依赖挡在门外（它允许 0.24–0.25，直接传类型会在版本不一致时编译失败）；
//! - 整段扫描包在 `catch_unwind` 里：第三方解码器遇到畸形输入 panic 时，宿主不能崩，
//!   记成 `internal` 让用户重试。
//!
//! `bounds` 的坐标系是「命中该结果的那次预处理」的图像坐标：命中原始图时就是原图坐标，
//! 命中旋转/缩放变体时是变体坐标；预览叠框只使用原始图坐标。

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, GrayImage, ImageError, ImageFormat, ImageReader};

use super::{DecodeFailure, DecodeLimits, DecodeResponse, DecodeResult};

/// 短边低于这个值就不必试了：模块已经糊在一起，放大也救不回来（设计文档）
const MIN_EDGE: u32 = 64;

/// 解码前把图缩到这个像素预算以内（设计文档：>16MP 缩到 16MP）
const DOWNSCALE_PIXELS: u64 = 16 * 1024 * 1024;

/// 短边低于这个值时额外试一次 2× 放大
const SMALL_EDGE: u32 = 400;

/// 像素超过这个值时额外试一次 0.5×
const LARGE_PIXELS: u64 = 4 * 1024 * 1024;

const MSG_CORRUPT: &str = "图片无法解码，可能文件损坏或扩展名不对";
const MSG_UNSUPPORTED: &str = "暂不支持这种图片格式；请转成 PNG/JPG 后重试";
const MSG_TOO_SMALL: &str = "图片太小，码的模块糊在一起了";
const MSG_NO_CODE: &str = "没找到二维码。确认图片清晰、码完整、四周留白 ≥4 个模块";
const MSG_DECODE_FAILED: &str = "检测到码，但解不出内容。可能被遮挡、变形或对比度太低";
const MSG_INTERNAL: &str = "解码时发生内部错误，请重试或反馈日志";

/// 解码一张图片（PNG / JPEG / GIF / WebP / BMP）里的所有二维码。
///
/// 图片级失败不返回 `Err`：统一放进 [`DecodeResponse::failure`]，前端按
/// `failure.code` 展示分类文案。只有 `limits` 本身被违反（too_large）等才会在这里
/// 直接给出响应，绝不会 panic —— 第三方解码被 `catch_unwind` 兜住。
pub fn decode_bytes(bytes: &[u8], limits: &DecodeLimits) -> DecodeResponse {
    let started = Instant::now();

    if bytes.is_empty() {
        return failure_response(
            "corrupt",
            MSG_CORRUPT,
            Some("图片内容为空".to_string()),
            0,
            started,
        );
    }
    if bytes.len() > limits.max_bytes {
        return failure_response(
            "too_large",
            &format!("图片超过 {} MB 上限", limits.max_bytes / 1024 / 1024),
            Some(format!("文件 {} 字节", bytes.len())),
            0,
            started,
        );
    }

    // ---- 格式：只认文件头，不信扩展名 ----
    let reader = match ImageReader::new(Cursor::new(bytes)).with_guessed_format() {
        Ok(reader) => reader,
        Err(error) => {
            return failure_response("corrupt", MSG_CORRUPT, Some(error.to_string()), 0, started)
        }
    };
    let Some(format) = reader.format() else {
        return failure_response(
            "unsupported",
            MSG_UNSUPPORTED,
            Some("无法从文件头识别图片格式".to_string()),
            0,
            started,
        );
    };
    if !is_supported(format) {
        return failure_response(
            "unsupported",
            MSG_UNSUPPORTED,
            Some(format!("检测到的格式是 {format:?}")),
            0,
            started,
        );
    }

    // ---- 尺寸：先读头部，不先解码整张图（防解压炸弹） ----
    let (width, height) = match reader.into_dimensions() {
        Ok(size) => size,
        Err(error) => {
            let (code, message) = classify_image_error(&error);
            return failure_response(code, message, Some(error.to_string()), 0, started);
        }
    };
    if width == 0 || height == 0 {
        return failure_response(
            "corrupt",
            MSG_CORRUPT,
            Some(format!("图片尺寸异常：{width}×{height}")),
            0,
            started,
        );
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > limits.max_edge || height > limits.max_edge || pixels > limits.max_pixels {
        return failure_response(
            "too_large",
            "图片超过尺寸上限（边长 20000px / 5000 万像素）",
            Some(format!(
                "图片 {width}×{height} = {pixels} 像素；上限为边长 {}px / {} 像素",
                limits.max_edge, limits.max_pixels
            )),
            0,
            started,
        );
    }
    if width.min(height) < MIN_EDGE {
        return failure_response(
            "too_small",
            MSG_TOO_SMALL,
            Some(format!("图片 {width}×{height}，短边小于 {MIN_EDGE}px")),
            0,
            started,
        );
    }

    // ---- 解码为灰度图 ----
    let base = match load_luma(bytes, format) {
        Ok(image) => image,
        Err(error) => {
            return failure_response(error.code, error.message, Some(error.detail), 0, started)
        }
    };
    let base = shrink_to_budget(base);

    // ---- 变体尝试：命中即停 ----
    let (base_width, base_height) = base.dimensions();
    let mut attempts: u8 = 0;
    let mut saw_grids = false;
    let mut decode_errors: Vec<String> = Vec::new();
    let mut panicked: Option<String> = None;
    let mut results: Vec<DecodeResult> = Vec::new();

    for variant in variant_plan(base_width, base_height) {
        let Some(image) = variant.render(&base) else {
            continue;
        };
        attempts = attempts.saturating_add(1);
        match catch_unwind(AssertUnwindSafe(|| scan(&image))) {
            Ok(outcome) => {
                saw_grids |= outcome.grid_count > 0;
                decode_errors.extend(outcome.errors);
                if !outcome.results.is_empty() {
                    results = outcome.results;
                    break;
                }
            }
            Err(payload) => panicked = Some(panic_message(payload)),
        }
    }

    if !results.is_empty() {
        return DecodeResponse {
            results,
            attempts,
            duration_ms: elapsed_ms(started),
            failure: None,
        };
    }

    // ---- 失败分类 ----
    let failure = if let Some(detail) = panicked {
        DecodeFailure {
            code: "internal".to_string(),
            message: MSG_INTERNAL.to_string(),
            detail: Some(detail),
        }
    } else if saw_grids {
        DecodeFailure {
            code: "decode_failed".to_string(),
            message: MSG_DECODE_FAILED.to_string(),
            detail: Some(summarize(&decode_errors, attempts)),
        }
    } else {
        DecodeFailure {
            code: "no_code".to_string(),
            message: MSG_NO_CODE.to_string(),
            detail: Some(format!("共尝试 {attempts} 种预处理，未检测到定位图案")),
        }
    };

    DecodeResponse {
        results,
        attempts,
        duration_ms: elapsed_ms(started),
        failure: Some(failure),
    }
}

// ---------------------------------------------------------------------------
// 图片读取
// ---------------------------------------------------------------------------

/// 图片读取失败在转换为 [`DecodeFailure`] 前的内部表示。
struct LoadError {
    code: &'static str,
    message: &'static str,
    detail: String,
}

impl LoadError {
    fn from_image(error: &ImageError) -> Self {
        let (code, message) = classify_image_error(error);
        Self {
            code,
            message,
            detail: error.to_string(),
        }
    }
}

fn is_supported(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::WebP
            | ImageFormat::Bmp
    )
}

fn classify_image_error(error: &ImageError) -> (&'static str, &'static str) {
    match error {
        ImageError::Unsupported(_) => ("unsupported", MSG_UNSUPPORTED),
        ImageError::Limits(_) => ("too_large", "图片超过解码资源上限"),
        ImageError::Decoding(_) => ("corrupt", MSG_CORRUPT),
        ImageError::IoError(_) => ("corrupt", MSG_CORRUPT),
        ImageError::Parameter(_) => ("corrupt", MSG_CORRUPT),
        ImageError::Encoding(_) => ("corrupt", MSG_CORRUPT),
    }
}

/// 解码成灰度图；GIF 只取第一帧。
fn load_luma(bytes: &[u8], format: ImageFormat) -> Result<GrayImage, LoadError> {
    let image = if format == ImageFormat::Gif {
        let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))
            .map_err(|error| LoadError::from_image(&error))?;
        let frame = decoder
            .into_frames()
            .next()
            .ok_or_else(|| LoadError {
                code: "corrupt",
                message: MSG_CORRUPT,
                detail: "GIF 没有可用的帧".to_string(),
            })?
            .map_err(|error| LoadError::from_image(&error))?;
        DynamicImage::ImageRgba8(frame.into_buffer())
    } else {
        ImageReader::with_format(Cursor::new(bytes), format)
            .decode()
            .map_err(|error| LoadError::from_image(&error))?
    };
    Ok(image.to_luma8())
}

/// 超过 16MP 时等比缩小；返回的图仍然足够识别（最小边远大于 64px）。
fn shrink_to_budget(image: GrayImage) -> GrayImage {
    let (width, height) = image.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= DOWNSCALE_PIXELS {
        return image;
    }
    let scale = (DOWNSCALE_PIXELS as f64 / pixels as f64).sqrt();
    let new_width = ((f64::from(width) * scale).round() as u32).max(1);
    let new_height = ((f64::from(height) * scale).round() as u32).max(1);
    image::imageops::resize(&image, new_width, new_height, FilterType::Triangle)
}

// ---------------------------------------------------------------------------
// 预处理变体
// ---------------------------------------------------------------------------

/// 设计文档的变体序列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Original,
    Inverted,
    Upscaled,
    Rotated90,
    Rotated180,
    Rotated270,
    Halved,
}

impl Variant {
    /// 生成该变体的图像；超出内存预算或没有意义时返回 `None`（跳过，不计入 attempts）。
    fn render(self, base: &GrayImage) -> Option<GrayImage> {
        let (width, height) = base.dimensions();
        match self {
            Variant::Original => Some(base.clone()),
            Variant::Inverted => {
                let mut inverted = base.clone();
                image::imageops::invert(&mut inverted);
                Some(inverted)
            }
            Variant::Upscaled => {
                let (new_width, new_height) = (width.saturating_mul(2), height.saturating_mul(2));
                if u64::from(new_width) * u64::from(new_height) > DOWNSCALE_PIXELS {
                    return None;
                }
                Some(image::imageops::resize(
                    base,
                    new_width,
                    new_height,
                    FilterType::Nearest,
                ))
            }
            Variant::Rotated90 => Some(image::imageops::rotate90(base)),
            Variant::Rotated180 => Some(image::imageops::rotate180(base)),
            Variant::Rotated270 => Some(image::imageops::rotate270(base)),
            Variant::Halved => {
                let (new_width, new_height) = (width / 2, height / 2);
                if new_width < 2 || new_height < 2 {
                    return None;
                }
                Some(image::imageops::resize(
                    base,
                    new_width,
                    new_height,
                    FilterType::Triangle,
                ))
            }
        }
    }
}

/// 按设计文档生成尝试序列（顺序即优先级；命中即停）。
fn variant_plan(width: u32, height: u32) -> Vec<Variant> {
    let short = width.min(height);
    let mut plan = vec![Variant::Original, Variant::Inverted];
    if short < SMALL_EDGE {
        plan.push(Variant::Upscaled);
    }
    plan.push(Variant::Rotated90);
    plan.push(Variant::Rotated180);
    plan.push(Variant::Rotated270);
    if u64::from(width) * u64::from(height) > LARGE_PIXELS {
        plan.push(Variant::Halved);
    }
    plan
}

// ---------------------------------------------------------------------------
// 检测与解码
// ---------------------------------------------------------------------------

/// 单次变体扫描的结果。
struct ScanOutcome {
    results: Vec<DecodeResult>,
    grid_count: usize,
    errors: Vec<String>,
}

/// 在一个灰度图上检测所有二维码网格并逐个解码。
fn scan(image: &GrayImage) -> ScanOutcome {
    let (width, height) = image.dimensions();
    let (width, height) = (width as usize, height as usize);
    let pixels = image.as_raw();

    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| pixels[y * width + x]);
    let grids = prepared.detect_grids();
    let grid_count = grids.len();

    let mut results: Vec<DecodeResult> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for grid in &grids {
        match grid.decode() {
            Ok((metadata, text)) => {
                // 同一个码被重复检测到（重叠网格）时按 text 去重
                if results.iter().any(|existing| existing.text == text) {
                    continue;
                }
                results.push(DecodeResult {
                    text,
                    version: u8::try_from(metadata.version.0).ok(),
                    ecc: ecc_name(metadata.ecc_level).map(str::to_string),
                    bounds: Some(bounds_of(&grid.bounds)),
                });
            }
            Err(error) => errors.push(error.to_string()),
        }
    }

    ScanOutcome {
        results,
        grid_count,
        errors,
    }
}

/// `rqrr` 的 `MetaData::ecc_level` 是**格式信息里的 2 位 EC 指示符原值**
/// （ISO/IEC 18004 Table 12：`00`=M、`01`=L、`10`=H、`11`=Q），
/// 不是 L/M/Q/H 的枚举顺序 —— 按枚举顺序映射会把 L 和 M 对调。
fn ecc_name(level: u16) -> Option<&'static str> {
    match level {
        0b00 => Some("M"),
        0b01 => Some("L"),
        0b10 => Some("H"),
        0b11 => Some("Q"),
        _ => None,
    }
}

/// 网格四角（左上、右上、右下、左下）→ `[[x, y]; 4]`
fn bounds_of(bounds: &[rqrr::Point; 4]) -> [[f64; 2]; 4] {
    std::array::from_fn(|index| [f64::from(bounds[index].x), f64::from(bounds[index].y)])
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        format!("解码器 panic：{message}")
    } else if let Some(message) = payload.downcast_ref::<String>() {
        format!("解码器 panic：{message}")
    } else {
        "解码器 panic（未知载荷）".to_string()
    }
}

fn summarize(errors: &[String], attempts: u8) -> String {
    if errors.is_empty() {
        return format!("共尝试 {attempts} 种预处理，检测到定位图案但未解出内容");
    }
    let joined = errors.join("; ");
    let truncated: String = joined.chars().take(500).collect();
    format!("共尝试 {attempts} 种预处理；解码错误：{truncated}")
}

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn failure_response(
    code: &str,
    message: &str,
    detail: Option<String>,
    attempts: u8,
    started: Instant,
) -> DecodeResponse {
    DecodeResponse {
        results: Vec::new(),
        attempts,
        duration_ms: elapsed_ms(started),
        failure: Some(DecodeFailure {
            code: code.to_string(),
            message: message.to_string(),
            detail,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qr::{encode as qr_encode, EcChoice, EcLevel, EncodeOptions};
    use image::Luma;

    /// 直接构造一个只含二维码模块的灰度图（scale 像素/模块，四周 4 模块 quiet zone）
    fn qr_image(text: &str, level: EcLevel, scale: u32) -> GrayImage {
        let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), level.to_qrcode())
            .expect("测试内容应能编码");
        let size = code.width();
        let colors = code.to_colors();
        let quiet = 4u32;
        let side = (size as u32 + quiet * 2) * scale;
        let mut image = GrayImage::from_pixel(side, side, Luma([255]));

        for y in 0..size {
            for x in 0..size {
                if colors[y * size + x] != qrcode::Color::Dark {
                    continue;
                }
                let origin_x = (quiet + x as u32) * scale;
                let origin_y = (quiet + y as u32) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        image.put_pixel(origin_x + dx, origin_y + dy, Luma([0]));
                    }
                }
            }
        }
        image
    }

    fn png_of(image: &GrayImage) -> Vec<u8> {
        let mut buffer = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut buffer), ImageFormat::Png)
            .expect("PNG 编码失败");
        buffer
    }

    fn qr_png(text: &str, level: EcLevel, scale: u32) -> Vec<u8> {
        png_of(&qr_image(text, level, scale))
    }

    fn gif_of(frames: &[GrayImage]) -> Vec<u8> {
        let mut buffer = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut buffer);
        encoder
            .encode_frames(frames.iter().map(|frame| {
                let rgba = DynamicImage::ImageLuma8(frame.clone()).to_rgba8();
                image::Frame::new(rgba)
            }))
            .expect("GIF 编码失败");
        drop(encoder);
        buffer
    }

    fn blank(width: u32, height: u32) -> GrayImage {
        GrayImage::from_pixel(width, height, Luma([255]))
    }

    fn next_random(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed >> 33
    }

    // ---------- 正常识别 ----------

    /// 内部 50 张变体门禁：10 种内容 × 5 种预处理，命中率必须 ≥92%。
    ///
    /// 这不是设计文档的「50 张真实照片」验收（后者需要人工采集样本），
    /// 但能在 CI 里守住「旋转/反色/不同尺寸不退化」这条底线。
    #[test]
    fn fifty_synthetic_variants_meet_the_internal_92_percent_gate() {
        let limits = DecodeLimits::default();
        let texts = [
            "https://example.com/path?q=1",
            "你好，世界 🎉",
            "WIFI:T:WPA;S:Office;P:p@ss;;",
            "BEGIN:VCARD\nFN:张三\nTEL:13800138000\nEND:VCARD",
            "mailto:a@example.com?subject=hi",
            "SMSTO:10086:hello",
            "tel:+8613800138000",
            "geo:31.2304,121.4737?z=15",
            "0123456789012345678901234567890123456789",
            "The quick brown fox jumps over the lazy dog 0123456789",
        ];
        let levels = [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H];
        let scales = [5, 6, 7, 8, 10];
        let mut passed = 0usize;
        let mut total = 0usize;

        for (index, text) in texts.iter().enumerate() {
            let level = levels[index % levels.len()];
            let scale = scales[index % scales.len()];
            let base = qr_image(text, level, scale);
            let variants = [
                base.clone(),
                image::imageops::rotate90(&base),
                image::imageops::rotate180(&base),
                image::imageops::rotate270(&base),
                {
                    let mut inverted = base.clone();
                    image::imageops::invert(&mut inverted);
                    inverted
                },
            ];
            for image in &variants {
                total += 1;
                let response = decode_bytes(&png_of(image), &limits);
                if response.results.iter().any(|result| result.text == *text) {
                    passed += 1;
                }
            }
        }

        assert_eq!(total, 50);
        assert!(
            passed * 100 >= total * 92,
            "50 张变体只识别出 {passed}/{total}，低于 92% 门禁"
        );
    }

    #[test]
    fn decodes_generated_png_for_every_ecc_level() {
        let limits = DecodeLimits::default();
        let texts = [
            "https://example.com/path?q=1",
            "你好，世界 🎉",
            "WIFI:T:WPA;S:Office;P:p@ss;;",
        ];
        for level in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H] {
            for text in texts {
                let bytes = qr_png(text, level, 8);
                let response = decode_bytes(&bytes, &limits);
                assert!(
                    response.failure.is_none(),
                    "{} 级 {text} 解码失败: {:?}",
                    level.as_str(),
                    response.failure
                );
                assert_eq!(response.results.len(), 1);
                assert_eq!(response.results[0].text, text);
                assert_eq!(response.results[0].ecc.as_deref(), Some(level.as_str()));
                assert!(response.results[0].version.is_some());
                assert!(response.attempts >= 1);
            }
        }
    }

    #[test]
    fn reports_version_ecc_and_bounds() {
        let text = "HELLO-KITOVA";
        let expected = qr_encode(
            text,
            &EncodeOptions {
                ecc: EcChoice::Fixed(EcLevel::M),
                has_logo: false,
                version: None,
            },
        )
        .expect("应能编码");

        let image = qr_image(text, EcLevel::M, 8);
        let (width, height) = image.dimensions();
        let response = decode_bytes(&png_of(&image), &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);

        let result = &response.results[0];
        assert_eq!(result.version, Some(expected.version));
        assert_eq!(result.ecc.as_deref(), Some("M"));

        let bounds = result.bounds.expect("rqrr 应给出四角坐标");
        for [x, y] in bounds {
            assert!(x >= 0.0 && x <= f64::from(width), "x={x} 越界");
            assert!(y >= 0.0 && y <= f64::from(height), "y={y} 越界");
        }
    }

    #[test]
    fn decodes_gif_first_frame() {
        let image = qr_image("GIF-FIRST-FRAME", EcLevel::M, 8);
        let (width, height) = image.dimensions();
        // 第二帧是纯白：只取第一帧才能解出内容
        let bytes = gif_of(&[image, blank(width, height)]);
        let response = decode_bytes(&bytes, &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);
        assert_eq!(response.results[0].text, "GIF-FIRST-FRAME");
    }

    // ---------- 变体 ----------

    #[test]
    fn decodes_rotated_images() {
        let base = qr_image("ROTATE-ME-1234", EcLevel::M, 6);
        let rotations = [
            ("90", image::imageops::rotate90(&base)),
            ("180", image::imageops::rotate180(&base)),
            ("270", image::imageops::rotate270(&base)),
        ];
        for (label, image) in rotations {
            let response = decode_bytes(&png_of(&image), &DecodeLimits::default());
            assert!(response.failure.is_none(), "旋转 {label}° 失败");
            assert_eq!(response.results[0].text, "ROTATE-ME-1234");
        }
    }

    #[test]
    fn decodes_inverted_image_via_fallback() {
        let base = qr_image("INVERTED-CODE", EcLevel::Q, 8);
        let mut inverted = base.clone();
        image::imageops::invert(&mut inverted);

        let response = decode_bytes(&png_of(&inverted), &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);
        assert_eq!(response.results[0].text, "INVERTED-CODE");
        assert!(
            response.attempts >= 2,
            "反色图必须走到第二个变体，实际 attempts={}",
            response.attempts
        );
    }

    #[test]
    fn decodes_small_image_via_upscale() {
        // V1 码 21 模块 + 8 quiet zone = 29 模块 ×4 = 116px（短边 <400，触发 2×）
        let bytes = qr_png("S", EcLevel::L, 4);
        let response = decode_bytes(&bytes, &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);
        assert_eq!(response.results[0].text, "S");
    }

    #[test]
    fn decodes_large_image_via_half_scale() {
        // 4.36MP > 4MP 阈值：计划里会多一个 0.5× 变体
        let image = qr_image("LARGE-IMAGE-2026", EcLevel::M, 72);
        assert!(u64::from(image.width()) * u64::from(image.height()) > LARGE_PIXELS);
        let response = decode_bytes(&png_of(&image), &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);
        assert_eq!(response.results[0].text, "LARGE-IMAGE-2026");
    }

    // ---------- 多码与去重 ----------

    #[test]
    fn decodes_multiple_codes_in_one_image() {
        let texts = [
            "https://a.example/1",
            "https://b.example/2",
            "WIFI:T:WPA;S:Lab;P:12345678;;",
        ];
        let images: Vec<GrayImage> = texts
            .iter()
            .map(|text| qr_image(text, EcLevel::M, 6))
            .collect();
        let gap = 40u32;
        let width: u32 = images.iter().map(|image| image.width() + gap).sum::<u32>() + gap;
        let height = images.iter().map(|image| image.height()).max().unwrap() + gap * 2;
        let mut canvas = blank(width, height);

        let mut x = gap;
        for image in &images {
            image::imageops::replace(&mut canvas, image, i64::from(x), i64::from(gap));
            x += image.width() + gap;
        }

        let response = decode_bytes(&png_of(&canvas), &DecodeLimits::default());
        assert!(response.failure.is_none(), "{:?}", response.failure);
        assert_eq!(response.results.len(), texts.len());

        let mut got: Vec<&str> = response
            .results
            .iter()
            .map(|result| result.text.as_str())
            .collect();
        got.sort_unstable();
        let mut want = texts.to_vec();
        want.sort_unstable();
        assert_eq!(got, want);
    }

    #[test]
    fn duplicate_text_in_one_image_is_deduped() {
        let image = qr_image("SAME-CODE-TWICE", EcLevel::M, 6);
        let gap = 40u32;
        let mut canvas = blank(image.width() * 2 + gap * 3, image.height() + gap * 2);
        image::imageops::replace(&mut canvas, &image, i64::from(gap), i64::from(gap));
        image::imageops::replace(
            &mut canvas,
            &image,
            i64::from(image.width() + gap * 2),
            i64::from(gap),
        );

        let response = decode_bytes(&png_of(&canvas), &DecodeLimits::default());
        assert_eq!(response.results.len(), 1, "同图同内容只保留一条");
        assert_eq!(response.results[0].text, "SAME-CODE-TWICE");
    }

    // ---------- 失败分类 ----------

    #[test]
    fn blank_image_yields_no_code() {
        let response = decode_bytes(&png_of(&blank(400, 400)), &DecodeLimits::default());
        assert!(response.results.is_empty());
        let failure = response.failure.expect("纯色图应给出失败分类");
        assert_eq!(failure.code, "no_code");
        assert!(failure.message.contains("没找到二维码"));
        assert!(response.attempts >= 1);
    }

    #[test]
    fn truncated_png_is_corrupt() {
        let bytes = qr_png("TRUNCATED", EcLevel::M, 8);
        let truncated = &bytes[..bytes.len() / 2];
        let response = decode_bytes(truncated, &DecodeLimits::default());
        assert!(response.results.is_empty());
        assert_eq!(response.failure.unwrap().code, "corrupt");
    }

    #[test]
    fn empty_bytes_are_corrupt() {
        let response = decode_bytes(&[], &DecodeLimits::default());
        assert_eq!(response.failure.unwrap().code, "corrupt");
    }

    #[test]
    fn unsupported_header_is_reported() {
        // HEIC 的文件头：本项目只编译了 png/jpeg/gif/webp/bmp，识别不出格式
        let heic = b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00heicmif1heic";
        let response = decode_bytes(heic, &DecodeLimits::default());
        assert!(response.results.is_empty());
        assert_eq!(response.failure.unwrap().code, "unsupported");
    }

    #[test]
    fn file_size_limit_is_enforced() {
        let limits = DecodeLimits {
            max_bytes: 16,
            ..DecodeLimits::default()
        };
        let response = decode_bytes(&[0u8; 32], &limits);
        assert!(response.results.is_empty());
        assert_eq!(response.failure.unwrap().code, "too_large");
    }

    #[test]
    fn edge_limit_is_enforced() {
        let limits = DecodeLimits {
            max_edge: 64,
            ..DecodeLimits::default()
        };
        let response = decode_bytes(&png_of(&blank(100, 100)), &limits);
        assert_eq!(response.failure.unwrap().code, "too_large");
    }

    #[test]
    fn pixel_limit_is_enforced() {
        let limits = DecodeLimits {
            max_pixels: 5_000,
            ..DecodeLimits::default()
        };
        let response = decode_bytes(&png_of(&blank(100, 100)), &limits);
        assert_eq!(response.failure.unwrap().code, "too_large");
    }

    #[test]
    fn tiny_image_is_too_small() {
        let response = decode_bytes(&png_of(&blank(40, 40)), &DecodeLimits::default());
        assert_eq!(response.failure.unwrap().code, "too_small");
    }

    // ---------- 稳定性 ----------

    #[test]
    fn random_bytes_never_panic() {
        let limits = DecodeLimits::default();
        let mut seed = 0xDEAD_BEEF_2026_u64;
        for _ in 0..1000 {
            let len = (next_random(&mut seed) % 512) as usize;
            let mut bytes = vec![0u8; len];
            for byte in &mut bytes {
                *byte = (next_random(&mut seed) & 0xFF) as u8;
            }
            let response = decode_bytes(&bytes, &limits);
            assert!(response.results.is_empty(), "随机字节不应解出内容");
            assert!(response.failure.is_some(), "随机字节应给出失败分类");
        }
    }

    #[test]
    fn corrupted_png_header_does_not_panic() {
        // 合法签名 + 垃圾 IHDR：尺寸解析大概率失败，但不允许 panic
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&[0u8; 32]);
        let response = decode_bytes(&bytes, &DecodeLimits::default());
        assert!(response.results.is_empty());
        assert!(matches!(
            response.failure.unwrap().code.as_str(),
            "corrupt" | "unsupported" | "too_large" | "too_small"
        ));
    }
}
