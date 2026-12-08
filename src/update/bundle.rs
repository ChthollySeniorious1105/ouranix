// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{GITHUB, RELEASES, Result};
use semver::Version;

pub(super) struct Bundle {
    pub(super) filename: String,
    pub(super) member: String,
}

impl Bundle {
    pub(super) fn for_target(version: &Version, os: &str, arch: &str) -> Result<Self> {
        let (platform, extension, binary) = match (os, arch) {
            ("windows", "x86_64") => ("win64", "zip", "ouranix.exe"),
            ("linux", "x86_64") => ("linux-x64", "tar.gz", "ouranix"),
            ("macos", "x86_64" | "aarch64") => ("macos-universal", "zip", "ouranix"),
            _ => return Err(format!("No upstream release bundle for {os}/{arch}").into()),
        };
        let root = format!("Ouranix-v{version}-{platform}");
        Ok(Self {
            filename: format!("{root}.{extension}"),
            member: format!("{root}/{binary}"),
        })
    }
}

pub(super) fn fetch_asset(
    agent: &ureq::Agent,
    version: &Version,
    name: &str,
) -> Result<ureq::Body> {
    let url = format!("{GITHUB}{RELEASES}/download/v{version}/{name}");
    let response = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Cannot download {url}: {e}"))?;
    Ok(response.into_body())
}

pub(super) fn checksum(agent: &ureq::Agent, version: &Version, filename: &str) -> Result<String> {
    let sums = fetch_asset(agent, version, &format!("SHA256SUMS-v{version}.txt"))?
        .into_with_config()
        .limit(128 * 1024)
        .read_to_string()?;
    Ok(checksum_for(&sums, filename)?.to_ascii_lowercase())
}

fn checksum_for<'a>(sums: &'a str, filename: &str) -> Result<&'a str> {
    let mut matches = sums
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .filter(|(_, name)| name.trim() == filename);
    let (hash, _) = matches
        .next()
        .ok_or_else(|| format!("No SHA-256 published for {filename}"))?;
    if matches.next().is_some() || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(format!("Invalid SHA-256 entry for {filename}").into());
    }
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_only_bundles_built_by_the_release_workflow() {
        let version = Version::new(1, 10, 0);
        for (os, arch, suffix) in [
            ("windows", "x86_64", "win64.zip"),
            ("linux", "x86_64", "linux-x64.tar.gz"),
            ("macos", "x86_64", "macos-universal.zip"),
            ("macos", "aarch64", "macos-universal.zip"),
        ] {
            let bundle = Bundle::for_target(&version, os, arch).unwrap();
            assert_eq!(bundle.filename, format!("Ouranix-v1.10.0-{suffix}"));
        }
        assert!(Bundle::for_target(&version, "linux", "aarch64").is_err());
    }

    #[test]
    fn checksum_must_be_unique_valid_and_for_the_exact_filename() {
        let hash = "ab".repeat(32);
        let line = format!("{hash}  bundle.zip\r\n");
        assert_eq!(checksum_for(&line, "bundle.zip").unwrap(), hash);
        assert!(checksum_for(&line, "other.zip").is_err());
        assert!(checksum_for(&line.repeat(2), "bundle.zip").is_err());
        assert!(checksum_for("bad  bundle.zip", "bundle.zip").is_err());
        assert!(checksum_for(&line.replace('a', "g"), "bundle.zip").is_err());
    }
}
