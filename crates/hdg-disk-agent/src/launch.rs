//! Programmes ouverts depuis une notification, toujours à la demande de l'utilisateur.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

const GUI: &str = "hdg-disk-gui";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// Dossier à ouvrir avec le gestionnaire de fichiers du bureau.
    Folder(PathBuf),
    /// Volume chiffré dont l'interface doit demander la phrase secrète.
    Unlock(PathBuf),
}

impl Launch {
    fn command(self) -> Command {
        let (program, args): (OsString, Vec<OsString>) = match self {
            // `xdg-open` suit l'association du bureau pour `inode/directory`.
            Self::Folder(path) => ("xdg-open".into(), vec![path.into()]),
            Self::Unlock(device) => (gui_program(), vec!["--unlock".into(), device.into()]),
        };
        let mut command = Command::new(program);
        command.args(args);
        command
    }
}

/// Fenêtre installée à côté de ce programme, sinon celle du `PATH`.
pub fn gui_program() -> OsString {
    std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name(GUI))
        .filter(|path| path.is_file())
        .map_or_else(|| GUI.into(), Into::into)
}

pub fn spawn(launch: Launch) -> Result<()> {
    let mut command = launch.command();
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|err| anyhow::anyhow!("{program} : {err}"))
        .context("lancement impossible")?;
    // Attendu ailleurs, pour ne pas laisser de processus zombie.
    std::thread::spawn(move || match child.wait() {
        Ok(status) if !status.success() => tracing::warn!("{program} a échoué ({status})"),
        _ => {}
    });
    Ok(())
}
