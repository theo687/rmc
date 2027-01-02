//! Updater: fragt die Releases auf GitHub ab, lädt den Windows-Installer und
//! startet ihn. Braucht keine Anmeldung.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::engine::{Events, emit};
use crate::{CoreEvent, Update, UpdateAsset, UpdateState};

const RELEASES: &str = "https://api.github.com/repos/theo687/rmc/releases?per_page=100";
const INSTALLER: &str = "rmc-setup-windows-x86_64.exe";
/// So schreibt `release.yml` die Laufnummer des Builds in den Release-Text.
const BUILD_MARK: &str = "<!-- rmc-build:";

/// Laufnummer aus GitHub Actions; fehlt bei selbst gebauten Programmen.
const BUILD: Option<&str> = option_env!("GITHUB_RUN_NUMBER");

/// Stand eines Programms. Alle Builds zwischen zwei Releases tragen dieselbe
/// Version, erst die Laufnummer unterscheidet sie.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    version: Version,
    build: Option<u64>,
}

impl Stamp {
    fn current() -> Self {
        Self {
            version: Version::parse(env!("CARGO_PKG_VERSION")).expect("Version aus Cargo.toml"),
            build: BUILD.and_then(|build| build.parse().ok()),
        }
    }

    fn is_newer_than(&self, other: &Self) -> bool {
        self.version > other.version
            || (self.version == other.version
                && matches!((self.build, other.build), (Some(new), Some(old)) if new > old))
    }
}

/// Anzeige des laufenden Stands, z. B. „0.1.0 (Build 57)“.
pub fn current_version() -> String {
    match BUILD {
        Some(build) => format!("{} (Build {build})", env!("CARGO_PKG_VERSION")),
        None => env!("CARGO_PKG_VERSION").to_owned(),
    }
}

/// Nur eine per Installer eingerichtete App kann sich selbst ersetzen.
pub fn can_self_update() -> bool {
    cfg!(windows)
        && std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("unins000.exe")))
            .is_some_and(|uninstaller| uninstaller.is_file())
}

/// Startet den Installer. Die App muss sich direkt danach beenden; der
/// Installer startet sie wieder.
pub fn launch_installer(installer: &Path) -> std::io::Result<()> {
    std::process::Command::new(installer)
        .args([
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CLOSEAPPLICATIONS",
            "/RELAUNCH=1",
        ])
        .spawn()
        .map(drop)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:…`
    digest: Option<String>,
}

impl Release {
    /// `v0.2.0` und `v0.2.0-pre.57` meinen beide Version 0.2.0.
    fn stamp(&self) -> Option<Stamp> {
        let tag = self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name);
        let version = Version::parse(tag).ok()?;
        let build = self.body.as_deref().and_then(|body| {
            let rest = body.split_once(BUILD_MARK)?.1;
            rest.split_once("-->")?.0.trim().parse().ok()
        });
        Some(Stamp {
            version: Version::new(version.major, version.minor, version.patch),
            build,
        })
    }
}

/// Das neueste Release, das neuer als `current` ist.
fn newest(releases: Vec<Release>, prereleases: bool, current: &Stamp) -> Option<Update> {
    let (stamp, release) = releases
        .into_iter()
        .filter(|release| !release.draft && (prereleases || !release.prerelease))
        .filter_map(|release| Some((release.stamp()?, release)))
        .filter(|(stamp, _)| stamp.is_newer_than(current))
        .max_by(|(a, _), (b, _)| (&a.version, a.build).cmp(&(&b.version, b.build)))?;
    // Ohne Prüfsumme wird nichts ausgeführt; dann bleibt die Release-Seite.
    let installer = release
        .assets
        .into_iter()
        .find(|asset| asset.name == INSTALLER)
        .and_then(|asset| {
            Some(UpdateAsset {
                url: asset.browser_download_url,
                size: asset.size,
                sha256: asset.digest?.strip_prefix("sha256:")?.to_owned(),
            })
        });
    let mut version = stamp.version.to_string();
    if let Some(build) = stamp.build {
        version.push_str(&format!(" (Build {build})"));
    }
    Some(Update {
        version,
        prerelease: release.prerelease,
        page: release.html_url,
        installer,
    })
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("rmc-updater")
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()?)
}

async fn find(prereleases: bool) -> Result<Option<Update>> {
    let response = http()?
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?;
    let releases = serde_json::from_slice(&response.bytes().await?)
        .context("unerwartete Antwort von GitHub")?;
    Ok(newest(releases, prereleases, &Stamp::current()))
}

fn verify(asset: &UpdateAsset, size: u64, hash: &[u8]) -> Result<()> {
    ensure!(size == asset.size, "Datei unvollständig");
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    if !hex.eq_ignore_ascii_case(&asset.sha256) {
        bail!("Prüfsumme stimmt nicht");
    }
    Ok(())
}

async fn fetch(directory: &Path, asset: &UpdateAsset) -> Result<PathBuf> {
    // Frühere Installer werden nicht mehr gebraucht.
    let _ = tokio::fs::remove_dir_all(directory).await;
    tokio::fs::create_dir_all(directory).await?;
    let mut response = http()?.get(&asset.url).send().await?.error_for_status()?;
    let mut data = Vec::new();
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            (data.len() + chunk.len()) as u64 <= asset.size,
            "Datei größer als angekündigt"
        );
        hash.update(&chunk);
        data.extend_from_slice(&chunk);
    }
    verify(asset, data.len() as u64, &hash.finalize())?;
    let path = directory.join(INSTALLER);
    tokio::fs::write(&path, data).await?;
    Ok(path)
}

pub(crate) async fn check(prereleases: bool, events: Events) {
    let state = match find(prereleases).await {
        Ok(Some(update)) => UpdateState::Available(update),
        Ok(None) => UpdateState::UpToDate,
        Err(error) => UpdateState::CheckFailed(format!("{error:#}")),
    };
    emit(&events, CoreEvent::Update(state));
}

pub(crate) async fn download(directory: PathBuf, update: Update, events: Events) {
    let result = match &update.installer {
        Some(asset) => fetch(&directory, asset).await,
        None => Err(anyhow::anyhow!("dieses Release hat keinen Installer")),
    };
    let state = match result {
        Ok(installer) => UpdateState::Ready { update, installer },
        Err(error) => UpdateState::DownloadFailed {
            update,
            error: format!("{error:#}"),
        },
    };
    emit(&events, CoreEvent::Update(state));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(version: &str, build: Option<u64>) -> Stamp {
        Stamp {
            version: Version::parse(version).unwrap(),
            build,
        }
    }

    fn releases() -> Vec<Release> {
        serde_json::from_str(
            r#"[
              {"tag_name":"v0.3.0","html_url":"https://x/draft","draft":true},
              {"tag_name":"v0.2.0-pre.60","html_url":"https://x/60","prerelease":true,
               "body":"Neu\n<!-- rmc-build: 60 -->",
               "assets":[{"name":"rmc-setup-windows-x86_64.exe","browser_download_url":"https://x/60.exe",
                          "size":3,"digest":"sha256:abc"}]},
              {"tag_name":"v0.2.0-pre.58","html_url":"https://x/58","prerelease":true,
               "body":"<!-- rmc-build: 58 -->"},
              {"tag_name":"v0.1.0","html_url":"https://x/010","body":"<!-- rmc-build: 40 -->"},
              {"tag_name":"nightly","html_url":"https://x/n"}
            ]"#,
        )
        .unwrap()
    }

    #[test]
    fn prereleases_only_when_wanted() {
        let current = stamp("0.1.0", Some(40));
        assert_eq!(newest(releases(), false, &current), None);
        let update = newest(releases(), true, &current).unwrap();
        assert_eq!(update.version, "0.2.0 (Build 60)");
        assert!(update.prerelease);
        assert_eq!(update.installer.unwrap().sha256, "abc");
    }

    #[test]
    fn same_version_is_ordered_by_build() {
        assert!(newest(releases(), true, &stamp("0.2.0", Some(59))).is_some());
        assert_eq!(newest(releases(), true, &stamp("0.2.0", Some(60))), None);
        // Ohne eigene Laufnummer zählt nur die Version.
        assert_eq!(newest(releases(), true, &stamp("0.2.0", None)), None);
        // Nie zurück auf eine ältere Version.
        assert_eq!(newest(releases(), true, &stamp("0.4.0", Some(1))), None);
    }

    #[test]
    fn download_must_match_size_and_checksum() {
        let asset = UpdateAsset {
            url: String::new(),
            size: 3,
            sha256: "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD".into(),
        };
        let hash = Sha256::digest(b"abc");
        assert!(verify(&asset, 3, &hash).is_ok());
        assert!(verify(&asset, 2, &hash).is_err());
        assert!(verify(&asset, 3, &Sha256::digest(b"abd")).is_err());
    }
}
