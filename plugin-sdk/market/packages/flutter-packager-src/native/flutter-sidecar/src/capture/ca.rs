//! 本机 CA 证书生成、持久化、DER 导出与 Android `subject_hash_old` 计算。

use ::time::{format_description, Duration, OffsetDateTime};
use md5::{Digest as Md5Digest, Md5};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use serde::Serialize;
use sha1::Sha1;
use std::fs;
use std::path::{Path, PathBuf};
use x509_parser::prelude::*;

const CA_KEY_FILE: &str = "kitova-ca-key.pem";
const CA_PEM_FILE: &str = "kitova-ca-cert.pem";
const CA_CER_FILE: &str = "kitova-ca-cert.cer";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaInfo {
    pub hash: String,
    pub subject: String,
    pub not_after: String,
    pub sha1: String,
    pub pem_path: String,
    pub cer_path: String,
    pub android_cert_path: String,
}

#[derive(Clone)]
pub struct LoadedCa {
    pub key_pem: String,
    pub cert_pem: String,
    pub info: CaInfo,
}

/// 插件抓包数据根目录：持久化在系统用户目录，绝不写入任何项目仓库。
pub fn capture_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("app.kitova.desktop")
                .join("plugin-data")
                .join("flutter-packager")
                .join("capture");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg)
            .join("app.kitova.desktop")
            .join("plugin-data")
            .join("flutter-packager")
            .join("capture");
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".kitova")
        .join("plugin-data")
        .join("flutter-packager")
        .join("capture")
}

pub fn ca_dir() -> PathBuf {
    capture_data_dir().join("ca")
}

pub fn ensure_ca(regenerate: bool) -> Result<LoadedCa, String> {
    ensure_ca_in(&ca_dir(), regenerate)
}

pub fn ensure_ca_in(dir: &Path, regenerate: bool) -> Result<LoadedCa, String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建 CA 目录失败：{e}"))?;
    let key_path = dir.join(CA_KEY_FILE);
    let pem_path = dir.join(CA_PEM_FILE);
    let cer_path = dir.join(CA_CER_FILE);

    let (key_pem, cert_pem, cert_der) =
        if !regenerate && key_path.is_file() && pem_path.is_file() && cer_path.is_file() {
            let key_pem =
                fs::read_to_string(&key_path).map_err(|e| format!("读取 CA 私钥失败：{e}"))?;
            let cert_pem =
                fs::read_to_string(&pem_path).map_err(|e| format!("读取 CA 证书失败：{e}"))?;
            let cert_der = fs::read(&cer_path).map_err(|e| format!("读取 CA DER 失败：{e}"))?;
            // 校验证书与私钥是否可正常解析，损坏则重建
            if KeyPair::from_pem(&key_pem).is_ok() && parse_x509_certificate(&cert_der).is_ok() {
                (key_pem, cert_pem, cert_der)
            } else {
                generate_ca_files(dir)?
            }
        } else {
            generate_ca_files(dir)?
        };

    let info = inspect_cert_der(&cert_der, &pem_path, &cer_path, dir)?;
    let android_path = PathBuf::from(&info.android_cert_path);
    if !android_path.is_file() || regenerate {
        fs::write(&android_path, &cert_pem)
            .map_err(|e| format!("写入 Android 证书文件失败：{e}"))?;
    }

    Ok(LoadedCa {
        key_pem,
        cert_pem,
        info,
    })
}

pub fn build_issuer(ca: &LoadedCa) -> Result<Issuer<'static, KeyPair>, String> {
    let key_pair = KeyPair::from_pem(&ca.key_pem).map_err(|e| format!("解析 CA 私钥失败：{e}"))?;
    Issuer::from_ca_cert_pem(&ca.cert_pem, key_pair).map_err(|e| format!("构造 CA 签发器失败：{e}"))
}

fn generate_ca_files(dir: &Path) -> Result<(String, String, Vec<u8>), String> {
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "Kitova Device Capture CA");
    dn.push(DnType::OrganizationName, "Kitova DevTools");
    params.distinguished_name = dn;
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(3650);

    let key_pair = KeyPair::generate().map_err(|e| format!("生成 CA 密钥失败：{e}"))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| format!("自签 CA 证书失败：{e}"))?;

    let key_pem = key_pair.serialize_pem();
    let cert_pem = cert.pem();
    let cert_der = cert.der().to_vec();

    fs::write(dir.join(CA_KEY_FILE), &key_pem).map_err(|e| format!("写入 CA 私钥失败：{e}"))?;
    fs::write(dir.join(CA_PEM_FILE), &cert_pem).map_err(|e| format!("写入 CA 证书失败：{e}"))?;
    fs::write(dir.join(CA_CER_FILE), &cert_der).map_err(|e| format!("写入 CA DER 失败：{e}"))?;

    Ok((key_pem, cert_pem, cert_der))
}

/// 等价于 OpenSSL `x509 -subject_hash_old`：MD5(subject DER) 前 4 字节小端十六进制。
pub fn subject_hash_old_from_subject_der(subject_der: &[u8]) -> String {
    let digest = Md5::digest(subject_der);
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        digest[3], digest[2], digest[1], digest[0]
    )
}

fn inspect_cert_der(
    cert_der: &[u8],
    pem_path: &Path,
    cer_path: &Path,
    dir: &Path,
) -> Result<CaInfo, String> {
    let (_, cert) =
        parse_x509_certificate(cert_der).map_err(|e| format!("解析 X.509 证书失败：{e}"))?;
    let hash = subject_hash_old_from_subject_der(cert.subject().as_raw());
    let subject = cert.subject().to_string();
    let not_after = format_x509_time(cert.validity().not_after.timestamp());
    let sha1_bytes = Sha1::digest(cert_der);
    let sha1 = sha1_bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let android_cert_path = dir.join(format!("{hash}.0"));

    Ok(CaInfo {
        hash,
        subject,
        not_after,
        sha1,
        pem_path: crate::adb::display_path(pem_path),
        cer_path: crate::adb::display_path(cer_path),
        android_cert_path: crate::adb::display_path(&android_cert_path),
    })
}

fn format_x509_time(unix_secs: i64) -> String {
    let fmt = format_description::parse_borrowed::<2>("[year]-[month]-[day]").ok();
    match (OffsetDateTime::from_unix_timestamp(unix_secs), fmt) {
        (Ok(dt), Some(f)) => dt.format(&f).unwrap_or_else(|_| unix_secs.to_string()),
        _ => unix_secs.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_persists_and_regenerates_ca() {
        let dir = std::env::temp_dir().join(format!(
            "kitova-ca-test-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let first = ensure_ca_in(&dir, false).expect("generate ca");
        assert_eq!(first.info.hash.len(), 8);
        assert!(first.info.hash.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(first.info.sha1.len(), 40);
        assert!(Path::new(&first.info.pem_path).is_file());
        assert!(Path::new(&first.info.cer_path).is_file());
        assert!(Path::new(&first.info.android_cert_path).is_file());
        assert!(build_issuer(&first).is_ok());

        // 复用持久化证书
        let second = ensure_ca_in(&dir, false).expect("reload ca");
        assert_eq!(first.info.sha1, second.info.sha1);
        assert_eq!(first.info.hash, second.info.hash);

        // 重新生成产生新指纹
        let third = ensure_ca_in(&dir, true).expect("regen ca");
        assert_ne!(first.info.sha1, third.info.sha1);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn subject_hash_old_matches_little_endian_md5_prefix() {
        // Known bytes -> check exact byte reversal of md5[0..4]
        let input = b"kitova-subject-der";
        let digest = Md5::digest(input);
        let expected = format!(
            "{:02x}{:02x}{:02x}{:02x}",
            digest[3], digest[2], digest[1], digest[0]
        );
        assert_eq!(subject_hash_old_from_subject_der(input), expected);
    }
}
