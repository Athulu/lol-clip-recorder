//! Aktualizacja aplikacji z release'ów na GitHubie, tylko na żądanie użytkownika.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::ErrorInfo;

const LATEST_RELEASE: &str =
    "https://api.github.com/repos/Athulu/lol-clip-recorder/releases/latest";
/// Instalator z innego adresu jest odrzucany.
const DOWNLOADS: &str = "https://github.com/Athulu/lol-clip-recorder/releases/download/";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
/// Wielokrotność obecnego rozmiaru instalatora (58 MB).
const MAX_INSTALLER_BYTES: u64 = 500_000_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Najdłuższa przerwa w odbieraniu danych.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateInfo {
    /// Numer nowszej wersji albo `None`, gdy zainstalowana jest najnowsza.
    pub available: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// Suma kontrolna liczona przez GitHuba, np. `sha256:ab12…`.
    digest: Option<String>,
    browser_download_url: String,
}

/// Instalator nowszej wersji.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    url: String,
    size: u64,
    sha256: String,
}

/// Pilnuje jednej aktualizacji naraz i pamięta instalator do uruchomienia po zamknięciu.
#[derive(Default)]
pub struct Updater {
    busy: AtomicBool,
    installer: Mutex<Option<PathBuf>>,
}

/// Zwalnia [`Updater`] także po błędzie.
pub struct Busy<'a>(&'a Updater);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

impl Updater {
    pub fn begin(&self) -> Result<Busy<'_>, ErrorInfo> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(ErrorInfo::new("update_running"));
        }
        Ok(Busy(self))
    }

    pub fn install_on_exit(&self, installer: PathBuf) {
        *self.installer() = Some(installer);
    }

    /// Wywoływane po domknięciu nagrania, bo instalator zamyka działającą aplikację.
    pub fn launch_installer(&self) {
        let Some(installer) = self.installer().take() else {
            return;
        };
        // `/P` pokazuje sam postęp, a `/R` uruchamia potem aplikację.
        let launched = Command::new(&installer)
            .args(["/P", "/R", "/UPDATE"])
            .spawn();
        if let Err(err) = launched {
            eprintln!("{}: {err}", installer.display());
        }
    }

    fn installer(&self) -> std::sync::MutexGuard<'_, Option<PathBuf>> {
        self.installer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn check_failed(detail: impl std::fmt::Display) -> ErrorInfo {
    ErrorInfo::new("update_check").with("detail", detail)
}

fn download_failed(detail: impl std::fmt::Display) -> ErrorInfo {
    ErrorInfo::new("update_download").with("detail", detail)
}

fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        // GitHub odrzuca zapytania bez tego nagłówka.
        .user_agent("lol-clip-recorder")
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .build()
}

/// Nowsza wersja albo `None`, gdy zainstalowana jest najnowsza.
pub async fn find() -> Result<Option<Update>, ErrorInfo> {
    let response = client()
        .map_err(check_failed)?
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(check_failed)?;
    let text = response.text().await.map_err(check_failed)?;
    newer_release(&text, CURRENT_VERSION)
}

fn newer_release(json: &str, current: &str) -> Result<Option<Update>, ErrorInfo> {
    let release: Release = serde_json::from_str(json).map_err(check_failed)?;
    let version = release.tag_name.trim_start_matches('v');
    let latest = parse_version(version).ok_or_else(|| ErrorInfo::new("update_invalid"))?;
    if parse_version(current).is_some_and(|current| latest <= current) {
        return Ok(None);
    }
    let update = release.assets.into_iter().find_map(|asset| {
        let sha256 = asset.digest?.strip_prefix("sha256:")?.to_lowercase();
        let trusted = asset.name.ends_with(INSTALLER_SUFFIX)
            && asset.browser_download_url.starts_with(DOWNLOADS)
            && asset.size <= MAX_INSTALLER_BYTES;
        trusted.then(|| Update {
            version: version.to_string(),
            url: asset.browser_download_url,
            size: asset.size,
            sha256,
        })
    });
    update
        .map(Some)
        .ok_or_else(|| ErrorInfo::new("update_invalid"))
}

/// Tylko `liczba.liczba.liczba`, więc wersji można użyć w nazwie pliku.
fn parse_version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Pobiera instalator do `dir` i sprawdza jego sumę. `progress` dostaje procenty.
pub async fn download(
    update: &Update,
    dir: &Path,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, ErrorInfo> {
    let mut response = client()
        .map_err(download_failed)?
        .get(&update.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(download_failed)?;

    let mut data = Vec::with_capacity(update.size as usize);
    let mut shown = None;
    while let Some(chunk) = response.chunk().await.map_err(download_failed)? {
        data.extend_from_slice(&chunk);
        if data.len() as u64 > update.size {
            return Err(ErrorInfo::new("update_invalid"));
        }
        let percent = (data.len() as u64 * 100 / update.size.max(1)) as u8;
        if shown != Some(percent) {
            shown = Some(percent);
            progress(percent);
        }
    }
    save_verified(&data, update, dir)
}

fn save_verified(data: &[u8], update: &Update, dir: &Path) -> Result<PathBuf, ErrorInfo> {
    let sum: String = Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if sum != update.sha256 {
        return Err(ErrorInfo::new("update_invalid"));
    }
    // Usuwa też instalatory z wcześniejszych aktualizacji.
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(download_failed)?;
    let path = dir.join(format!("LoL.Clip.Recorder_{}-setup.exe", update.version));
    fs::write(&path, data).map_err(download_failed)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn release(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","assets":[
                {{"name":"notes.txt","size":1,"digest":null,"browser_download_url":"x"}},
                {{"name":"LoL.Clip.Recorder_x64-setup.exe","size":3,"digest":{digest},
                  "browser_download_url":"{url}"}}]}}"#
        )
    }

    fn valid(tag: &str) -> String {
        release(
            tag,
            &format!("{DOWNLOADS}{tag}/a.exe"),
            &format!("\"sha256:{ABC_SHA256}\""),
        )
    }

    #[test]
    fn only_newer_release_is_offered() {
        let version = |tag: &str, current: &str| {
            newer_release(&valid(tag), current)
                .unwrap()
                .map(|update| update.version)
        };
        assert_eq!(version("v1.2.0", "1.2.0"), None);
        assert_eq!(version("v1.1.9", "1.2.0"), None);
        assert_eq!(version("v1.10.0", "1.9.0").as_deref(), Some("1.10.0"));
        assert_eq!(version("v2.0.0", "1.9.9").as_deref(), Some("2.0.0"));
    }

    #[test]
    fn untrusted_release_is_rejected() {
        let sum = format!("\"sha256:{ABC_SHA256}\"");
        let good = format!("{DOWNLOADS}v9.0.0/a.exe");
        for json in [
            release("v9.0.0", "https://example.com/a.exe", &sum),
            release("v9.0.0", &good, "null"),
            release("v9.0.0/../x", &good, &sum),
            r#"{"tag_name":"v9.0.0","assets":[]}"#.to_string(),
        ] {
            assert_eq!(
                newer_release(&json, "1.0.0").unwrap_err().code,
                "update_invalid"
            );
        }
        assert_eq!(
            newer_release("{", "1.0.0").unwrap_err().code,
            "update_check"
        );
    }

    #[test]
    fn installer_with_wrong_checksum_is_not_saved() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("update");
        let update = newer_release(&valid("v9.0.0"), "1.0.0").unwrap().unwrap();

        assert!(save_verified(b"abd", &update, &target).is_err());
        assert!(!target.exists());

        let path = save_verified(b"abc", &update, &target).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"abc");
    }

    #[test]
    fn one_update_at_a_time() {
        let updater = Updater::default();
        let busy = updater.begin().unwrap();
        assert!(updater.begin().is_err());
        drop(busy);
        assert!(updater.begin().is_ok());
    }

    /// Pobiera prawdziwy instalator z GitHuba, ale go nie uruchamia.
    #[test]
    #[ignore = "wymaga internetu: cargo test downloads_real -- --ignored"]
    fn downloads_real_release() {
        let dir = tempdir().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            find().await.unwrap();
            let json = client().unwrap().get(LATEST_RELEASE).send().await.unwrap();
            let update = newer_release(&json.text().await.unwrap(), "0.0.1")
                .unwrap()
                .unwrap();
            let mut last = 0;
            let path = download(&update, dir.path(), |percent| last = percent)
                .await
                .unwrap();
            assert_eq!(last, 100);
            assert_eq!(fs::metadata(&path).unwrap().len(), update.size);
            eprintln!("{} {}", update.version, path.display());
        });
    }
}
