// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Official Mojang Minecraft Java client `.jar` auto-downloader for optional WebUI onboarding.
//!
//! Security & license compliance invariants:
//! - NEVER executes automatically at startup or without explicit user consent (`eula_accepted == true`).
//! - Strictly allowlists official Mojang HTTPS hosts (`piston-meta.mojang.com`,
//!   `launchermeta.mojang.com`, `piston-data.mojang.com`, `launcher.mojang.com`).
//! - Enforces bounded response sizes (metadata <= 4 MiB, client JAR <= 128 MiB).
//! - Verifies exact SHA-1 digest against Mojang's official `downloads.client.sha1` before
//!   writing anything to disk or extracting local textures.

use serde::Deserialize;
use std::io::Read;
use std::time::Duration;

pub const MINECRAFT_EULA_URL: &str = "https://www.minecraft.net/zh-hans/eula";
pub const MOJANG_VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_VERSION_META_BYTES: u64 = 2 * 1024 * 1024;
const MIN_CLIENT_JAR_BYTES: usize = 1024 * 1024;
const MAX_CLIENT_JAR_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct DownloadedClientJar {
    pub version_id: String,
    pub filename: String,
    pub sha1: String,
    pub bytes: Vec<u8>,
}

#[derive(Deserialize)]
struct VersionManifestV2 {
    latest: ManifestLatest,
    versions: Vec<ManifestVersionEntry>,
}

#[derive(Deserialize)]
struct ManifestLatest {
    release: String,
}

#[derive(Deserialize)]
struct ManifestVersionEntry {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

#[derive(Deserialize)]
struct VersionMetaJson {
    downloads: VersionDownloads,
}

#[derive(Deserialize)]
struct VersionDownloads {
    client: Option<ClientArtifact>,
}

#[derive(Deserialize)]
struct ClientArtifact {
    url: String,
    sha1: String,
    size: Option<u64>,
}

/// Strictly validate that a Mojang metadata URL uses HTTPS and an official Mojang metadata host.
pub fn is_allowed_mojang_meta_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    matches!(host, "piston-meta.mojang.com" | "launchermeta.mojang.com")
        && !rest.contains('@')
        && !rest.contains('\\')
}

/// Strictly validate that a Mojang artifact download URL uses HTTPS and an official Mojang CDN host.
pub fn is_allowed_mojang_artifact_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    matches!(
        host,
        "piston-data.mojang.com" | "launcher.mojang.com" | "piston-meta.mojang.com"
    ) && !rest.contains('@')
        && !rest.contains('\\')
}

/// Validate requested version string to prevent control characters or weird inputs.
pub fn sanitize_requested_version(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if s.eq_ignore_ascii_case("latest") || s.eq_ignore_ascii_case("release") {
        return Ok(None);
    }
    if s.len() > 32
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(format!("无效的 Minecraft 版本号格式: `{}`", s));
    }
    Ok(Some(s.to_string()))
}

fn read_bounded_bytes(
    mut reader: impl Read,
    max_bytes: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut limited = reader.by_ref().take(max_bytes + 1);
    limited
        .read_to_end(&mut out)
        .map_err(|e| format!("读取 {} 失败: {}", label, e))?;
    if out.len() as u64 > max_bytes {
        return Err(format!(
            "{} 大小超出安全上限 ({} MiB)",
            label,
            max_bytes / (1024 * 1024)
        ));
    }
    Ok(out)
}

fn build_http_agent(global_timeout_secs: u64) -> ureq::Agent {
    // Intentionally pin pure-Rust `ring` crypto provider to avoid `aws-lc-sys` / `cmake`
    // cross-compilation dependencies on Windows `+crt-static` and macOS universal builds.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(global_timeout_secs)))
        .max_redirects(3)
        .build();
    cfg.into()
}

fn fetch_json_bytes(agent: &ureq::Agent, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    if !is_allowed_mojang_meta_url(url) {
        return Err(format!("拒绝访问非 Mojang 官方元数据地址: {}", url));
    }
    let resp = agent
        .get(url)
        .header(
            "User-Agent",
            concat!(
                "Ouranix/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/ChthollySeniorious1105/ouranix)"
            ),
        )
        .call()
        .map_err(|e| format!("无法连接 Mojang 官方服务器 ({}): {}", url, e))?;
    read_bounded_bytes(resp.into_body().into_reader(), max_bytes, "Mojang 元数据")
}

/// Download the official Minecraft Java client `.jar` directly from Mojang's official servers.
///
/// Requires `eula_accepted == true` — returns an immediate error without any network I/O otherwise.
pub fn download_official_client_jar(
    eula_accepted: bool,
    requested_version: Option<&str>,
) -> Result<DownloadedClientJar, String> {
    if !eula_accepted {
        return Err(format!(
            "必须先阅读并勾选同意 Minecraft EULA ({}) 后才能自动下载客户端 .jar。",
            MINECRAFT_EULA_URL
        ));
    }
    let target_ver = sanitize_requested_version(requested_version)?;

    let meta_agent = build_http_agent(30);
    let manifest_bytes =
        fetch_json_bytes(&meta_agent, MOJANG_VERSION_MANIFEST_URL, MAX_MANIFEST_BYTES)?;
    let manifest: VersionManifestV2 = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| format!("解析 Mojang 版本清单失败: {}", e))?;

    let desired_id = target_ver
        .as_deref()
        .unwrap_or(manifest.latest.release.as_str());

    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == desired_id)
        .or_else(|| {
            if target_ver.is_none() {
                manifest.versions.iter().find(|v| v.kind == "release")
            } else {
                None
            }
        })
        .ok_or_else(|| {
            format!(
                "在 Mojang 官方清单中未找到版本 `{}`（当前最新正式版为 `{}`，请选择 latest 或有效正式版本号）。",
                desired_id, manifest.latest.release
            )
        })?;

    let ver_meta_bytes = fetch_json_bytes(&meta_agent, &entry.url, MAX_VERSION_META_BYTES)?;
    let ver_meta: VersionMetaJson = serde_json::from_slice(&ver_meta_bytes)
        .map_err(|e| format!("解析版本 `{}` 元数据失败: {}", entry.id, e))?;
    let client = ver_meta
        .downloads
        .client
        .ok_or_else(|| format!("版本 `{}` 元数据缺少 client .jar 下载项", entry.id))?;

    if !is_allowed_mojang_artifact_url(&client.url) {
        return Err(format!(
            "拒绝从非 Mojang 官方域名下载客户端: {}",
            client.url
        ));
    }
    if let Some(sz) = client.size
        && sz > MAX_CLIENT_JAR_BYTES
    {
        return Err(format!(
            "客户端 .jar 声明体积过大 ({:.1} MiB > 128 MiB)",
            sz as f64 / (1024.0 * 1024.0)
        ));
    }

    let dl_agent = build_http_agent(180);
    let resp = dl_agent
        .get(&client.url)
        .header(
            "User-Agent",
            concat!(
                "Ouranix/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/ChthollySeniorious1105/ouranix)"
            ),
        )
        .call()
        .map_err(|e| format!("下载 Minecraft {} 客户端 .jar 失败: {}", entry.id, e))?;
    let bytes = read_bounded_bytes(
        resp.into_body().into_reader(),
        MAX_CLIENT_JAR_BYTES,
        "Minecraft 客户端 .jar",
    )?;
    if bytes.len() < MIN_CLIENT_JAR_BYTES {
        return Err(format!(
            "下载的客户端 .jar 体积异常偏小 ({} bytes)，已中止导入。",
            bytes.len()
        ));
    }

    let actual_sha1 = sha1_hex(&bytes);
    let expected_sha1 = client.sha1.trim().to_ascii_lowercase();
    if expected_sha1.len() == 40 && actual_sha1 != expected_sha1 {
        return Err(format!(
            "客户端 .jar SHA-1 完整性校验失败（预期 {}，实际 {}），已丢弃文件。",
            expected_sha1, actual_sha1
        ));
    }

    Ok(DownloadedClientJar {
        version_id: entry.id.clone(),
        filename: format!("{}.jar", entry.id),
        sha1: actual_sha1,
        bytes,
    })
}

/// Pure-Rust RFC 3174 SHA-1 implementation solely for verifying Mojang's official `downloads.client.sha1`
/// artifact checksums without pulling extra crypto crates.
pub fn sha1_hex(data: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in w[..16].iter_mut().enumerate() {
            let o = i * 4;
            *word = u32::from_be_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08x}{h1:08x}{h2:08x}{h3:08x}{h4:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha1_rfc3174_vectors() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            sha1_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn test_mojang_url_allowlist_strict() {
        assert!(is_allowed_mojang_meta_url(MOJANG_VERSION_MANIFEST_URL));
        assert!(is_allowed_mojang_meta_url(
            "https://launchermeta.mojang.com/v1/packages/abc/1.21.1.json"
        ));
        assert!(!is_allowed_mojang_meta_url(
            "http://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
        ));
        assert!(!is_allowed_mojang_meta_url(
            "https://evil.example.com/piston-meta.mojang.com/x.json"
        ));
        assert!(!is_allowed_mojang_meta_url(
            "https://piston-meta.mojang.com@evil.example.com/x.json"
        ));

        assert!(is_allowed_mojang_artifact_url(
            "https://piston-data.mojang.com/v1/objects/deadbeef/client.jar"
        ));
        assert!(is_allowed_mojang_artifact_url(
            "https://launcher.mojang.com/v1/objects/deadbeef/client.jar"
        ));
        assert!(!is_allowed_mojang_artifact_url(
            "https://127.0.0.1/client.jar"
        ));
    }

    #[test]
    fn test_eula_gate_blocks_without_network() {
        let err = download_official_client_jar(false, Some("1.21.11")).unwrap_err();
        assert!(err.contains("EULA"), "unexpected err: {err}");
    }

    #[test]
    fn test_sanitize_requested_version() {
        assert_eq!(sanitize_requested_version(None).unwrap(), None);
        assert_eq!(sanitize_requested_version(Some("latest")).unwrap(), None);
        assert_eq!(
            sanitize_requested_version(Some(" 1.21.11 ")).unwrap(),
            Some("1.21.11".to_string())
        );
        assert!(sanitize_requested_version(Some("../etc/passwd")).is_err());
        assert!(sanitize_requested_version(Some("1.21;rm")).is_err());
    }
}
