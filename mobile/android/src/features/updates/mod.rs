//! Checks GitHub Releases for a newer Android build and hands the APK to the
//! system package installer.

use serde::Deserialize;
use std::time::Duration;

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "android")]
pub use android::{install, listen};

/// The version this build reports. Release builds set `STREAM_TUBE_VERSION` to
/// the tag they are built from so the app compares itself with the desktop
/// release it ships in.
pub const CURRENT: &str = match option_env!("STREAM_TUBE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// The GitHub repository whose releases are checked. Forks can build with
/// `STREAM_TUBE_UPDATE_REPO=owner/repo` to follow their own releases.
const REPOSITORY: &str = match option_env!("STREAM_TUBE_UPDATE_REPO") {
    Some(repository) => repository,
    None => "Avaneesh-Inamdar/Stream-Tube-Desktop",
};
const APK_SUFFIX: &str = "-android.apk";

/// Installer progress reported by the Java side. Any other value is a failure.
pub mod status {
    pub const DOWNLOADING: i32 = 0;
    pub const WAITING_FOR_USER: i32 = 1;
    pub const NEEDS_PERMISSION: i32 = 2;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub apk: String,
    pub page: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    UpToDate,
    Available(Update),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Asks GitHub for the latest published release. Blocking; run it off the UI thread.
pub fn check() -> Result<Check, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let bytes = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "StreamTube-Android")
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
        .map_err(|error| error.to_string())?;
    let release: Release = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    Ok(evaluate(release, CURRENT))
}

fn evaluate(release: Release, current: &str) -> Check {
    let version = release.tag_name.trim_start_matches('v').to_owned();
    if !is_newer(&version, current) {
        return Check::UpToDate;
    }
    // A release without an Android build is not an update for this app; the
    // release page is still offered so the user can see what changed.
    let apk = release
        .assets
        .into_iter()
        .find(|asset| asset.name.ends_with(APK_SUFFIX))
        .map(|asset| asset.browser_download_url)
        .unwrap_or_default();
    Check::Available(Update {
        version,
        apk,
        page: release.html_url,
    })
}

/// Compares `major.minor.patch[-pre]` versions. A pre-release sorts before the
/// same version without one; two pre-releases of one version compare as text.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    parse(candidate) > parse(current)
}

fn parse(version: &str) -> ([u64; 3], bool, String) {
    let version = version.trim().trim_start_matches('v');
    let (core, pre) = version.split_once('-').unwrap_or((version, ""));
    let mut numbers = [0; 3];
    for (slot, part) in numbers.iter_mut().zip(core.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    (numbers, pre.is_empty(), pre.to_owned())
}

#[cfg(not(target_os = "android"))]
pub fn install(_: &str) -> Result<(), String> {
    Err("Installing updates needs Android".to_owned())
}

#[cfg(not(target_os = "android"))]
pub fn listen(_: impl Fn(i32, i32) + Send + Sync + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, assets: &[&str]) -> Release {
        Release {
            tag_name: tag.to_owned(),
            html_url: format!("https://github.com/example/releases/tag/{tag}"),
            assets: assets
                .iter()
                .map(|name| Asset {
                    name: (*name).to_owned(),
                    browser_download_url: format!("https://example.com/{name}"),
                })
                .collect(),
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("1.0.10", "1.0.9"));
        assert!(is_newer("v1.1.0", "1.0.2"));
        assert!(is_newer("1.0.2", "0.1.0"));
        assert!(!is_newer("1.0.2", "1.0.2"));
        assert!(!is_newer("1.0.1", "1.0.2"));
    }

    #[test]
    fn pre_releases_sort_before_the_release() {
        assert!(is_newer("1.0.0", "1.0.0-alpha"));
        assert!(!is_newer("1.0.0-alpha", "1.0.0"));
        assert!(is_newer("0.7.7-alpha", "0.7.6-alpha"));
    }

    #[test]
    fn picks_the_android_apk() {
        let check = evaluate(
            release(
                "v1.0.3",
                &["StreamTube-1.0.3-setup.exe", "StreamTube-1.0.3-android.apk"],
            ),
            "1.0.2",
        );
        let Check::Available(update) = check else {
            panic!("expected an update")
        };
        assert_eq!(update.version, "1.0.3");
        assert_eq!(
            update.apk,
            "https://example.com/StreamTube-1.0.3-android.apk"
        );
    }

    #[test]
    fn newer_release_without_apk_has_no_download() {
        let Check::Available(update) = evaluate(release("v1.0.3", &["setup.exe"]), "1.0.2") else {
            panic!("expected an update")
        };
        assert!(update.apk.is_empty());
    }

    #[test]
    fn same_version_is_up_to_date() {
        assert_eq!(
            evaluate(
                release("v1.0.2", &["StreamTube-1.0.2-android.apk"]),
                "1.0.2"
            ),
            Check::UpToDate
        );
    }
}
