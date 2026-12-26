//! Réglages de l'agent, dans `~/.config/hdg-disk/agent.toml`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use hdg_disk_core::xdg_dir;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Monter les volumes amovibles dès leur branchement.
    pub automount: bool,
    pub notifications: bool,
    /// UUID des volumes à laisser tranquilles : ni montage ni notification.
    pub ignore: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            automount: true,
            notifications: true,
            ignore: Vec::new(),
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        xdg_dir("XDG_CONFIG_HOME", ".config").join("hdg-disk/agent.toml")
    }

    /// Lit les réglages. Un fichier absent vaut les réglages par défaut ; un fichier invalide est
    /// une erreur, car l'ignorer monterait un volume que l'utilisateur voulait écarter.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err).with_context(|| format!("lecture de {}", path.display())),
        };
        toml::from_str(&text).with_context(|| format!("réglages invalides : {}", path.display()))
    }

    pub(crate) fn ignores(&self, uuid: Option<&str>) -> bool {
        uuid.is_some_and(|uuid| {
            self.ignore
                .iter()
                .any(|ignored| ignored.eq_ignore_ascii_case(uuid))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_and_missing_keys_take_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.toml");
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        std::fs::write(&path, "ignore = [\"abcd-1234\"]").unwrap();
        let settings = Settings::load(&path).unwrap();
        assert!(settings.automount && settings.notifications);
        assert!(settings.ignores(Some("ABCD-1234")));
        assert!(!settings.ignores(None));
    }

    #[test]
    fn a_typo_is_an_error_rather_than_a_silent_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.toml");
        std::fs::write(&path, "automont = false").unwrap();
        let err = format!("{:#}", Settings::load(&path).unwrap_err());
        assert!(err.contains("agent.toml"), "{err}");
    }
}
