use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use serde::Deserialize;

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/Bitblender2/strata/releases/latest";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
pub const DISMISSED_KEY: &str = "updates.dismissed_version";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

pub fn fetch_newer_release() -> Result<Option<Release>> {
    let connector = native_tls::TlsConnector::new().context("setting up TLS")?;
    let agent = ureq::AgentBuilder::new()
        .timeout(REQUEST_TIMEOUT)
        .tls_connector(Arc::new(connector))
        .build();
    let response = agent
        .get(LATEST_RELEASE_URL)
        .set("User-Agent", concat!("Strata/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .call();
    let release: GithubRelease = match response {
        Ok(response) => serde_json::from_str(&response.into_string().context("reading the release")?).context("parsing the release")?,
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(error) => return Err(error).context("checking for updates"),
    };
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version = release.tag_name.trim_start_matches('v').to_string();
    Ok(is_newer(&version, env!("CARGO_PKG_VERSION")).then_some(Release { version, url: release.html_url }))
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().flatten().unwrap_or(0);
    let patch = parts.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
    }
}
