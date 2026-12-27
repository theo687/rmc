//! Ablage von Sitzung und SDK-Store unterhalb von `data_dir`.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use matrix_sdk::authentication::matrix::MatrixSession;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct SavedSession {
    pub homeserver: String,
    pub session: MatrixSession,
}

fn session_file(data_dir: &Path) -> PathBuf {
    data_dir.join("session.json")
}

pub(crate) fn sdk_store(data_dir: &Path) -> PathBuf {
    data_dir.join("store")
}

pub(crate) fn load(data_dir: &Path) -> Result<Option<SavedSession>> {
    match fs::read(session_file(data_dir)) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice(&bytes).context("Sitzungsdatei ist beschädigt")?,
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("Sitzungsdatei nicht lesbar"),
    }
}

/// Speichert das Zugriffstoken im Klartext; unter Unix nur für den Besitzer
/// lesbar. Der Schlüsselspeicher des Betriebssystems ist noch nicht angebunden.
pub(crate) fn save(data_dir: &Path, saved: &SavedSession) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(session_file(data_dir))?;
    file.write_all(&serde_json::to_vec(saved)?)?;
    Ok(())
}

/// Entfernt Sitzung und Store. Andere Dateien in `data_dir` bleiben liegen.
pub(crate) fn clear(data_dir: &Path) -> Result<()> {
    ignore_missing(fs::remove_file(session_file(data_dir)))?;
    ignore_missing(fs::remove_dir_all(sdk_store(data_dir)))?;
    Ok(())
}

fn ignore_missing(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
