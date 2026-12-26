//! Publie le faux UDisks2 des tests sur un bus privé, pour essayer hdg-disk sans toucher un disque.
//! Mode d'emploi : `scripts/demo-volumes.sh`.

#[allow(dead_code)]
#[path = "../tests/support/mod.rs"]
mod support;

use std::path::PathBuf;

use support::{Stick, StickVolume, plug, unplug};
use zbus::{ObjectServer, fdo, interface};

/// Branche et retire une clé à la demande, pour essayer l'agent.
struct Demo {
    mounts: PathBuf,
    plugged: u64,
}

fn stick() -> Stick {
    let volume = |format, label: &str| StickVolume {
        format,
        label: label.into(),
        failure: None,
    };
    Stick {
        device: "sdc",
        blocks: vec!["sdc1", "sdc2"],
        volumes: vec![volume("vfat", "VACANCES"), volume("crypto_LUKS", "")],
    }
}

#[interface(name = "io.github.hdg_zero.Disk.Demo")]
impl Demo {
    async fn plug(&mut self, #[zbus(object_server)] server: &ObjectServer) -> fdo::Result<()> {
        self.plugged += 1;
        Ok(plug(server, &stick(), self.plugged, &self.mounts).await?)
    }

    async fn unplug(&self, #[zbus(object_server)] server: &ObjectServer) -> fdo::Result<()> {
        Ok(unplug(server, &stick()).await?)
    }
}

fn main() -> zbus::Result<()> {
    let mounts = std::env::args_os()
        .nth(1)
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let builder = zbus::connection::Builder::system().name("org.freedesktop.UDisks2");
    let demo = Demo {
        mounts: mounts.clone(),
        plugged: 1,
    };
    let builder = support::serve(builder, &mounts)?.serve_at("/demo", demo);
    let _conn = zbus::block_on(builder.build())?;
    println!(
        "Faux UDisks2 prêt, phrase secrète : {}",
        support::PASSPHRASE
    );
    loop {
        std::thread::park();
    }
}
