//! Ablage von Sitzung und SDK-Store.
//!
//! Zugriffstoken und Store-Passwort liegen im Anmeldeinformationsspeicher des
//! Betriebssystems (Windows: Credential Manager, Linux: Secret Service). In
//! `data_dir` stehen nur unkritische Angaben und der verschlüsselte SDK-Store.
//!
//! Für Container und CI ohne Schlüsselspeicher legt `RMC_INSECURE_SECRETS=1`
//! die Geheimnisse stattdessen im Klartext in `data_dir` ab.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use matrix_sdk::authentication::matrix::MatrixSession;
use serde::{Deserialize, Serialize};

const SERVICE: &str = "rust-matrix-client";
const INSECURE_ENV: &str = "RMC_INSECURE_SECRETS";

/// Unkritischer Teil, liegt als `session.json` in `data_dir`.
#[derive(Serialize, Deserialize)]
pub(crate) struct Account {
    pub homeserver: String,
    /// Name des Eintrags im Schlüsselspeicher.
    pub id: String,
}

/// Geheimer Teil.
#[derive(Serialize, Deserialize)]
pub(crate) struct Secrets {
    pub store_passphrase: String,
    /// Fehlt, solange die Anmeldung noch läuft.
    pub session: Option<MatrixSession>,
}

fn account_file(data_dir: &Path) -> PathBuf {
    data_dir.join("session.json")
}

fn insecure_file(data_dir: &Path) -> PathBuf {
    data_dir.join("secrets.json")
}

pub(crate) fn sdk_store(data_dir: &Path) -> PathBuf {
    data_dir.join("store")
}

/// Zufälliger Hex-String mit 256 Bit.
pub(crate) fn random_hex() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| anyhow!("kein Zufall verfügbar: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) fn load_account(data_dir: &Path) -> Result<Option<Account>> {
    match fs::read(account_file(data_dir)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).context(
            "Sitzungsdatei ist unlesbar oder stammt aus einer alten Testversion; \
             bitte session.json und den Ordner store löschen",
        ),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("Sitzungsdatei nicht lesbar"),
    }
}

pub(crate) fn save_account(data_dir: &Path, account: &Account) -> Result<()> {
    write_private(&account_file(data_dir), &serde_json::to_vec(account)?)
}

// Die Zugriffe auf den Schlüsselspeicher blockieren, darum `spawn_blocking`.

pub(crate) async fn load_secrets(data_dir: &Path, id: &str) -> Result<Secrets> {
    let (data_dir, id) = (data_dir.to_owned(), id.to_owned());
    let bytes = blocking(move || {
        if insecure() {
            return Ok(fs::read(insecure_file(&data_dir))?);
        }
        Ok(entry(&id)?.get_secret()?)
    })
    .await
    .context("Zugangsdaten nicht im Schlüsselspeicher gefunden")?;
    serde_json::from_slice(&bytes).context("Zugangsdaten sind beschädigt")
}

pub(crate) async fn save_secrets(data_dir: &Path, id: &str, secrets: &Secrets) -> Result<()> {
    let (data_dir, id) = (data_dir.to_owned(), id.to_owned());
    let bytes = serde_json::to_vec(secrets)?;
    blocking(move || {
        if insecure() {
            return write_private(&insecure_file(&data_dir), &bytes);
        }
        Ok(entry(&id)?.set_secret(&bytes)?)
    })
    .await
    .context("Schlüsselspeicher des Betriebssystems nicht nutzbar")
}

/// Entfernt Sitzung, Geheimnisse und Store. Andere Dateien bleiben liegen.
pub(crate) async fn clear(data_dir: &Path) -> Result<()> {
    let account = load_account(data_dir).ok().flatten();
    let data_dir = data_dir.to_owned();
    blocking(move || {
        ignore_missing(fs::remove_file(insecure_file(&data_dir)))?;
        ignore_missing(fs::remove_file(account_file(&data_dir)))?;
        ignore_missing(fs::remove_dir_all(sdk_store(&data_dir)))?;
        // Cookies der Widgets. Ist die Ansicht noch offen, sperrt Windows die
        // Dateien; das darf die Abmeldung nicht aufhalten.
        let _ = fs::remove_dir_all(data_dir.join("webview"));
        // Zuletzt, damit ein gesperrter Schlüsselspeicher keine Dateien zurücklässt.
        if let Some(account) = account
            && !insecure()
        {
            match entry(&account.id)?.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    })
    .await
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}

fn insecure() -> bool {
    std::env::var_os(INSECURE_ENV).is_some_and(|value| value == "1")
}

fn entry(id: &str) -> Result<keyring_core::Entry> {
    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new()?;
    #[cfg(target_os = "linux")]
    let store = zbus_secret_service_keyring_store::Store::new()?;
    #[cfg(any(windows, target_os = "linux"))]
    {
        use keyring_core::api::CredentialStoreApi;
        Ok(store.build(SERVICE, id, None)?)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (SERVICE, id);
        anyhow::bail!("auf diesem Betriebssystem noch nicht unterstützt")
    }
}

/// Unter Unix nur für den Besitzer lesbar.
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)?;
    Ok(())
}

fn ignore_missing(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
