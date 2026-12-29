//! Lancement de la fenêtre : l'interface QML du dossier `ui`, affichée par Quickshell.
//!
//! La fenêtre lance `hdg-disk-gui --bridge`, lui écrit ses demandes et lit l'état à chaque
//! changement. Les deux processus vivent et s'arrêtent ensemble : aucun service ne reste.

use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

/// Dossier de l'interface, relatif au préfixe d'installation.
const UI: &str = "share/hdg-disk/ui";

/// Ce que la fenêtre montre à l'ouverture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// La fenêtre telle qu'elle est ; à la première ouverture, le dossier personnel est analysé.
    Show,
    Scan(PathBuf),
    /// Demande la phrase secrète de ce volume, sans lancer d'analyse.
    Unlock(String),
}

impl Start {
    /// En un mot. Les octets d'un chemin sont écrits en hexadécimal : il n'est pas toujours du texte.
    pub fn encode(&self) -> String {
        let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
        match self {
            Self::Show => "show".into(),
            Self::Scan(path) => format!("scan:{}", hex(path.as_os_str().as_bytes())),
            Self::Unlock(volume) => format!("unlock:{}", hex(volume.as_bytes())),
        }
    }

    pub fn decode(text: &str) -> Option<Self> {
        if text == "show" {
            return Some(Self::Show);
        }
        let (kind, hex) = text.split_once(':')?;
        let bytes = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect::<Option<Vec<u8>>>()?;
        match kind {
            "scan" => Some(Self::Scan(OsString::from_vec(bytes).into())),
            "unlock" => Some(Self::Unlock(String::from_utf8(bytes).ok()?)),
            _ => None,
        }
    }
}

/// Ouvre la fenêtre, ou s'adresse à celle qui est ouverte. Avec `toggle`, la ferme.
pub fn open(start: Start, toggle: bool) -> Result<()> {
    // Le dossier courant de la fenêtre déjà ouverte n'est pas forcément celui-ci.
    let start = match start {
        Start::Scan(path) => Start::Scan(std::path::absolute(&path).unwrap_or(path)),
        start => start,
    };
    let folder = ui_folder()?;
    let quickshell = || {
        let mut command = Command::new("quickshell");
        command.arg("--path").arg(&folder);
        command
    };
    let call = if toggle { "toggle" } else { "launch" };
    let running = quickshell()
        .args(["ipc", "call", "window", call])
        .args((!toggle).then(|| start.encode()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(missing)?;
    if running.success() {
        return Ok(());
    }
    let program = std::env::current_exe().context("programme introuvable")?;
    // Rien ici n'a besoin de la carte graphique : sans elle, la fenêtre s'ouvre plus vite et tient
    // dans moins de mémoire (mesures dans docs/ARCHITECTURE.md). `rhi` la rétablit.
    let renderer = std::env::var_os("QT_QUICK_BACKEND").unwrap_or_else(|| "software".into());
    let error = quickshell()
        .arg("--no-duplicate")
        .env("QT_QUICK_BACKEND", renderer)
        .env("HDG_DISK_PROGRAM", program)
        .env("HDG_DISK_START", start.encode())
        .exec();
    // Ne revient qu'en cas d'échec.
    Err(missing(error))
}

fn missing(error: io::Error) -> anyhow::Error {
    match error.kind() {
        io::ErrorKind::NotFound => anyhow!("quickshell est introuvable"),
        _ => error.into(),
    }
}

/// `HDG_DISK_UI` pendant le développement, sinon le dossier installé avec ce programme.
fn ui_folder() -> Result<PathBuf> {
    let installed = || {
        let program = std::env::current_exe().ok()?;
        let beside = program.parent()?.parent()?.join(UI);
        Some(beside).filter(|folder| folder.is_dir())
    };
    let folder = std::env::var_os("HDG_DISK_UI")
        .map(PathBuf::from)
        .or_else(installed)
        .unwrap_or_else(|| Path::new("/usr").join(UI));
    if !folder.join("shell.qml").exists() {
        bail!("la fenêtre n'est pas installée dans {}", folder.display());
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_survives_its_encoding() {
        let unreadable = OsString::from_vec(b"/tmp/\xff' \n".to_vec());
        for start in [
            Start::Show,
            Start::Scan(unreadable.into()),
            Start::Unlock("Clé \"USB\"".into()),
        ] {
            assert_eq!(Start::decode(&start.encode()), Some(start));
        }
        for text in ["", "scan", "scan:0", "scan:zz", "unlock:ff", "autre:00"] {
            assert!(
                matches!(Start::decode(text), None | Some(Start::Scan(_))),
                "{text}"
            );
        }
    }
}
