// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

mod bundle;

use semver::Version;
use std::error::Error;
use std::time::Duration;

const GITHUB: &str = "https://github.com";
const RELEASES: &str = "/ChthollySeniorious1105/ouranix/releases";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn http_agent() -> ureq::Agent {
    // Match the ring provider used by the portable builds (no aws-lc dependency).
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .https_only(true)
        .user_agent(concat!("Ouranix/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into()
}

fn release_version(location: &str) -> Result<Version> {
    let version = location
        .strip_prefix(GITHUB)
        .unwrap_or(location)
        .strip_prefix(RELEASES)
        .and_then(|path| path.strip_prefix("/tag/v"))
        .ok_or("Latest release did not redirect to an upstream version tag")?;
    Ok(Version::parse(version)?)
}

fn latest_version(agent: &ureq::Agent) -> Result<Version> {
    // GitHub redirects /latest to the published tag, without using the API rate limit.
    let url = format!("{GITHUB}{RELEASES}/latest");
    let response = agent
        .head(&url)
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()
        .map_err(|e| format!("Cannot check {url}: {e}"))?;
    let location = response
        .headers()
        .get("location")
        .filter(|_| response.status().is_redirection())
        .ok_or("No latest release tag returned by GitHub")?;
    release_version(location.to_str()?)
}

pub(super) fn run() -> Result<()> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let agent = http_agent();
    let latest = latest_version(&agent)?;
    if latest.cmp_precedence(&current).is_gt() {
        println!(
            "Ouranix v{latest} is available (installed v{current}): {GITHUB}{RELEASES}/tag/v{latest}"
        );
        let bundle =
            bundle::Bundle::for_target(&latest, std::env::consts::OS, std::env::consts::ARCH)?;
        let checksum = bundle::checksum(&agent, &latest, &bundle.filename)?;
        println!(
            "Download: {}\nSHA-256: {checksum}",
            bundle::asset_url(&latest, &bundle.filename)
        );
    } else {
        println!("No update available (installed v{current}, upstream v{latest}).");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_version_tags_from_upstream_releases() {
        let tag = format!("{RELEASES}/tag/v1.10.0");
        for location in [format!("{GITHUB}{tag}"), tag] {
            assert_eq!(release_version(&location).unwrap(), Version::new(1, 10, 0));
        }
        for location in [
            format!("https://example.org{RELEASES}/tag/v1.10.0"),
            format!("{GITHUB}/other/ouranix/releases/tag/v1.10.0"),
            format!("{RELEASES}/tag/v1.10.0/other"),
            format!("{RELEASES}/tag/nightly"),
        ] {
            assert!(release_version(&location).is_err(), "{location}");
        }
    }
}
