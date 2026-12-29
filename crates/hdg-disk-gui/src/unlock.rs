//! Déverrouillage d'un volume dans un processus enfant.
//!
//! La phrase secrète voyage dans un message D-Bus, dont les copies ne peuvent pas être effacées.
//! L'enfant les emporte en s'arrêtant : elles ne restent pas dans la mémoire du pont.

use std::io::{Read, Write};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result, bail};
use hdg_disk_volumes::Client;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use zeroize::Zeroizing;

use crate::secret::Secret;

/// Argument réservé qui fait de ce programme l'enfant.
pub const WORKER: &str = "--unlock-worker";

/// Interdit le vidage mémoire sur disque et la lecture par un autre processus du même utilisateur.
pub fn protect_memory() {
    if let Err(err) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        tracing::warn!("mémoire non protégée : {err}");
    }
}

/// Déverrouille le volume publié sous `object`. Renvoie le message à afficher.
pub fn in_child(object: &str, secret: Secret) -> Result<String> {
    let mut child = Command::new("/proc/self/exe")
        .args([WORKER, object])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("déverrouillage impossible à lancer")?;
    let secret = secret.into_inner();
    let mut input = child.stdin.take().context("entrée de l'enfant absente")?;
    // Un enfant arrêté trop tôt explique sa raison sur sa sortie.
    let _ = input.write_all(secret.as_bytes());
    drop((input, secret));

    let output = child.wait_with_output()?;
    let message = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    match output.status.success() {
        true => Ok(message),
        false if message.is_empty() => bail!("déverrouillage interrompu"),
        false => bail!(message),
    }
}

/// Corps de l'enfant : phrase secrète sur l'entrée standard, message sur la sortie.
pub fn work(object: &str) -> ExitCode {
    protect_memory();
    match unlock(object) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            println!("{err:#}");
            ExitCode::FAILURE
        }
    }
}

fn unlock(object: &str) -> Result<String> {
    // La capacité évite les copies qu'une chaîne laisse en s'agrandissant.
    let mut secret = Zeroizing::new(String::with_capacity(64 * 1024));
    std::io::stdin().read_to_string(&mut secret)?;
    let client = Client::connect()?;
    let state = client.state()?;
    let volume = state
        .volumes()
        .find(|volume| volume.object == object)
        .context("le volume n'est plus présent")?;
    let path = client.unlock(volume, secret)?;
    Ok(path.map_or("Volume déverrouillé".into(), |path| {
        format!("Déverrouillé et monté sur {}", path.display())
    }))
}
