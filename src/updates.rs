//! Whether a newer release is out. Only the number of the latest release is asked for,
//! and only when the user has agreed: nothing is downloaded or installed.

use std::time::Duration;

/// Where releases are downloaded from, by the user.
/// The project's main page.
pub const REPOSITORY: &str = "https://github.com/matjanss/OWNOScope";
pub const RELEASES: &str = "https://github.com/matjanss/OWNOScope/releases";
const LATEST: &str = "https://api.github.com/repos/matjanss/OWNOScope/releases/latest";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    /// Three numbers, with or without the `v` of a tag.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| p.parse().ok());
        let version = Version([parts.next()??, parts.next()??, parts.next()??]);
        parts.next().is_none().then_some(version)
    }

    /// The version that is running.
    pub fn running() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is three numbers")
    }

    /// The page of this release.
    pub fn page(self) -> String {
        format!("{RELEASES}/tag/v{self}")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// The version in GitHub's answer about the latest release.
fn read(answer: &[u8]) -> Result<Version, String> {
    let json: serde_json::Value = serde_json::from_slice(answer).map_err(|e| format!("unreadable answer: {e}"))?;
    let tag = json["tag_name"].as_str().ok_or("the answer names no release")?;
    Version::parse(tag).ok_or_else(|| format!("{tag:?} is not a version number"))
}

/// Ask GitHub for the latest release. Blocks until done.
pub fn latest() -> Result<Version, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
    let answer = agent
        .get(LATEST)
        // GitHub refuses requests that do not name a program.
        .header("User-Agent", "ownoscope")
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1 << 20).read_to_vec())
        .map_err(|e| e.to_string())?;
    read(&answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("v0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.4.0"), v("0.4.0"));
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        assert_eq!(v("1.2.3").page(), format!("{RELEASES}/tag/v1.2.3"));
        for bad in ["", "v1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1", "vv1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        Version::running();
    }

    #[test]
    fn the_answer_is_read() {
        assert_eq!(read(br#"{"tag_name": "v0.5.0", "name": "x"}"#), Ok(Version([0, 5, 0])));
        for bad in [&br#"{"message": "rate limit"}"#[..], b"<html>", br#"{"tag_name": "nightly"}"#] {
            assert!(read(bad).is_err());
        }
    }

    /// Needs the network: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn github_names_a_latest_release() {
        latest().unwrap();
    }
}
