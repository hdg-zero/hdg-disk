//! Client synchrone d'UDisks2 et surveillance des branchements.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use futures_util::{StreamExt, stream};
use zbus::fdo::ManagedObjects;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant, block_on};
use zeroize::Zeroizing;

use crate::busy::processes_using;
use crate::model::{
    Drive, IFACE_ATA, IFACE_FILESYSTEM, IFACE_NVME, StorageState, Volume, VolumeContent,
};
use crate::props::Props;

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
/// Opérations en cours, sans effet sur l'état lu.
const JOBS: &str = "/org/freedesktop/UDisks2/jobs/";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
/// Un branchement émet des dizaines de signaux : ils sont regroupés avant de relire l'état.
const SETTLE: Duration = Duration::from_millis(200);
/// Délai au-delà duquel l'état est relu même si les signaux continuent.
const MAX_DELAY: Duration = Duration::from_secs(1);

type Options<'a> = HashMap<&'a str, Variant<'a>>;

pub struct Client {
    conn: Connection,
}

impl Client {
    /// Se connecte au bus système. UDisks2 est démarré par D-Bus à la première demande.
    pub fn connect() -> Result<Self> {
        let conn = block_on(Connection::system()).context("connexion au bus système impossible")?;
        Ok(Self::with_connection(conn))
    }

    pub fn with_connection(conn: Connection) -> Self {
        Self { conn }
    }

    /// Lit les disques et volumes présents.
    pub fn state(&self) -> Result<StorageState> {
        self.read(Detail::Full)
    }

    fn read(&self, detail: Detail) -> Result<StorageState> {
        let reply = self.call(ROOT, OBJECT_MANAGER, "GetManagedObjects", &())?;
        let objects: ManagedObjects = reply.body().deserialize()?;

        let mut nvme_attributes = HashMap::new();
        for (path, interfaces) in &objects {
            if detail == Detail::Volumes
                || !interfaces.keys().any(|name| name.as_str() == IFACE_NVME)
            {
                continue;
            }
            // Échoue tant que le disque n'a pas été lu : ses attributs restent alors inconnus.
            match self.nvme_attributes(path.as_str()) {
                Ok(attributes) => {
                    nvme_attributes.insert(path.to_string(), attributes);
                }
                Err(err) => tracing::debug!("attributs NVMe de {path} : {err:#}"),
            }
        }
        Ok(StorageState::from_objects(objects, &nvme_attributes))
    }

    fn nvme_attributes(&self, drive: &str) -> Result<HashMap<String, OwnedVariant>> {
        let reply = self.call(drive, IFACE_NVME, "SmartGetAttributes", &(Options::new(),))?;
        Ok(reply.body().deserialize()?)
    }

    /// Monte le volume et renvoie son point de montage.
    pub fn mount(&self, volume: &Volume, read_only: bool) -> Result<PathBuf> {
        match &volume.content {
            VolumeContent::Filesystem { mount_points, .. } => {
                if let Some(path) = mount_points.first() {
                    bail!(
                        "{} est déjà monté sur {}",
                        volume.display_name(),
                        path.display()
                    );
                }
            }
            VolumeContent::Encrypted { .. } => {
                bail!(
                    "{} est chiffré : déverrouillez-le d'abord",
                    volume.display_name()
                )
            }
            _ => bail!(
                "{} ne contient pas de système de fichiers",
                volume.display_name()
            ),
        }
        let mut options = Options::new();
        if read_only {
            options.insert("options", Variant::from("ro"));
        }
        self.request_mount(volume, options)
            .map_err(explain)
            .with_context(|| format!("montage de {}", volume.display_name()))
    }

    /// Monte le volume sans qu'aucune demande de mot de passe puisse surgir.
    ///
    /// Renvoie `None` si un autre programme l'a monté entre-temps.
    pub fn mount_unattended(&self, volume: &Volume) -> Result<Option<PathBuf>> {
        let options = Options::from([("auth.no_user_interaction", Variant::from(true))]);
        match self.request_mount(volume, options) {
            Ok(path) => Ok(Some(path)),
            Err(zbus::Error::MethodError(name, ..))
                if name.as_str() == "org.freedesktop.UDisks2.Error.AlreadyMounted" =>
            {
                Ok(None)
            }
            Err(err) => Err(explain(err).context(format!("montage de {}", volume.display_name()))),
        }
    }

    fn request_mount(&self, volume: &Volume, options: Options<'_>) -> zbus::Result<PathBuf> {
        let reply = self.request(&volume.object, IFACE_FILESYSTEM, "Mount", &(options,))?;
        let path: String = reply.body().deserialize()?;
        Ok(path.into())
    }

    /// Démonte le volume de tous ses points de montage.
    pub fn unmount(&self, volume: &Volume) -> Result<()> {
        if volume.is_critical() {
            bail!("{} est utilisé par le système", volume.display_name());
        }
        let mount_points = volume.mount_points();
        if mount_points.is_empty() {
            bail!("{} n'est pas monté", volume.display_name());
        }
        for mount_point in mount_points {
            self.call(
                &volume.object,
                IFACE_FILESYSTEM,
                "Unmount",
                &(Options::new(),),
            )
            .map_err(|err| match processes_using(mount_point) {
                users if users.is_empty() => err,
                users => anyhow!("utilisé par {}", users.join(", ")),
            })
            .with_context(|| format!("démontage de {}", mount_point.display()))?;
        }
        Ok(())
    }

    /// Déverrouille un volume chiffré et monte son contenu si c'est un système de fichiers.
    pub fn unlock(
        &self,
        volume: &Volume,
        passphrase: Zeroizing<String>,
    ) -> Result<Option<PathBuf>> {
        match &volume.content {
            VolumeContent::Encrypted { unlocked: None } => {}
            VolumeContent::Encrypted { .. } => {
                bail!("{} est déjà déverrouillé", volume.display_name())
            }
            _ => bail!("{} n'est pas chiffré", volume.display_name()),
        }
        self.call(
            &volume.object,
            "org.freedesktop.UDisks2.Encrypted",
            "Unlock",
            &(passphrase.as_str(), Options::new()),
        )
        .with_context(|| format!("déverrouillage de {}", volume.display_name()))?;

        let state = self.state()?;
        let inner = state
            .volumes()
            .find(|candidate| candidate.object == volume.object)
            .and_then(|container| container.with_contents().nth(1));
        match inner {
            Some(inner) if matches!(inner.content, VolumeContent::Filesystem { .. }) => {
                match inner.mount_points().first() {
                    Some(path) => Ok(Some(path.clone())),
                    None => self.mount(inner, false).map(Some),
                }
            }
            _ => Ok(None),
        }
    }

    /// Démonte le contenu d'un volume chiffré, puis le verrouille.
    pub fn lock(&self, volume: &Volume) -> Result<()> {
        let VolumeContent::Encrypted { unlocked } = &volume.content else {
            bail!("{} n'est pas chiffré", volume.display_name());
        };
        let Some(inner) = unlocked else {
            bail!("{} est déjà verrouillé", volume.display_name());
        };
        if inner.with_contents().any(Volume::is_critical) {
            bail!("{} est utilisé par le système", volume.display_name());
        }
        self.release(inner)?;
        self.call(
            &volume.object,
            "org.freedesktop.UDisks2.Encrypted",
            "Lock",
            &(Options::new(),),
        )
        .with_context(|| format!("verrouillage de {}", volume.display_name()))?;
        Ok(())
    }

    /// Démonte et verrouille ce qui doit l'être pour libérer le volume.
    fn release(&self, volume: &Volume) -> Result<()> {
        match &volume.content {
            VolumeContent::Filesystem { mount_points, .. } if !mount_points.is_empty() => {
                self.unmount(volume)
            }
            VolumeContent::Encrypted { unlocked: Some(_) } => self.lock(volume),
            _ => Ok(()),
        }
    }

    /// Libère tous les volumes du disque, puis l'éteint ou éjecte son support.
    pub fn eject(&self, drive: &Drive) -> Result<()> {
        if !drive.can_eject() {
            bail!("{} n'est pas amovible ou sert au système", drive.name);
        }
        for volume in &drive.volumes {
            self.release(volume)?;
        }
        let method = if drive.can_power_off {
            "PowerOff"
        } else {
            "Eject"
        };
        self.call(
            &drive.object,
            "org.freedesktop.UDisks2.Drive",
            method,
            &(Options::new(),),
        )
        .with_context(|| format!("éjection de {}", drive.name))?;
        Ok(())
    }

    /// Relit les données SMART du disque, quitte à le réveiller.
    pub fn refresh_health(&self, drive: &Drive) -> Result<()> {
        if !drive.smart {
            bail!("{} ne publie pas sa santé", drive.name);
        }
        let interface = if drive.is_nvme() {
            IFACE_NVME
        } else {
            IFACE_ATA
        };
        self.call(&drive.object, interface, "SmartUpdate", &(Options::new(),))
            .with_context(|| format!("lecture SMART de {}", drive.name))?;
        Ok(())
    }

    fn call<B>(&self, path: &str, interface: &str, method: &str, body: &B) -> Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.request(path, interface, method, body).map_err(explain)
    }

    fn request<B>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        block_on(
            self.conn
                .call_method(Some(SERVICE), path, Some(interface), method, body),
        )
    }
}

/// Ce que [`watch`] suit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Full,
    /// Sans la santé : UDisks2 la relit toutes les dix minutes, ce qui réveillerait pour rien.
    Volumes,
}

/// État relu après un changement, avec ce que la comparaison de deux états ne montre pas.
#[derive(Debug, Clone, Default)]
pub struct Update {
    pub state: StorageState,
    /// Volumes montés (`true`) ou démontés depuis l'état précédent, par objet, même s'ils ont
    /// disparu depuis.
    pub mounts: HashMap<String, bool>,
    /// UDisks2 a redémarré : les dates de détection ont été recalculées.
    pub restarted: bool,
}

enum Signal {
    Changed,
    MountPoints { object: String, mounted: bool },
    Service { running: bool },
}

/// Transmet l'état initial, puis l'état à chaque changement, tant que `on_change` le demande.
///
/// Bloque le thread appelant sans le réveiller entre deux signaux. Un arrêt d'UDisks2 est attendu
/// sans le relancer, et l'état est relu à son retour.
pub fn watch(
    client: &Client,
    detail: Detail,
    mut on_change: impl FnMut(Result<Update>) -> ControlFlow<()>,
) -> Result<()> {
    let storage = MatchRule::builder()
        .msg_type(Type::Signal)
        .path_namespace(ROOT)
        .build()?;
    let service = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .add_arg(SERVICE)
        .build()?;
    // Abonnement avant la première lecture : aucun changement ne passe entre les deux.
    let mut signals = stream::select(
        block_on(MessageStream::for_match_rule(storage, &client.conn, None))?,
        block_on(MessageStream::for_match_rule(service, &client.conn, None))?,
    );
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(Ok(message)) = block_on(signals.next()) {
            if let Some(signal) = Signal::read(&message, detail)
                && tx.send(signal).is_err()
            {
                break;
            }
        }
    });

    let mut pending = Update::default();
    let mut running = true;
    loop {
        if running {
            let update = client.read(detail).map(|state| Update {
                state,
                ..std::mem::take(&mut pending)
            });
            if on_change(update).is_break() {
                return Ok(());
            }
        }
        let mut signal = rx.recv().context("connexion à UDisks2 perdue")?;
        let deadline = Instant::now() + MAX_DELAY;
        loop {
            match signal {
                Signal::Changed => {}
                Signal::MountPoints { object, mounted } => {
                    pending.mounts.insert(object, mounted);
                }
                Signal::Service { running: now } => {
                    running = now;
                    pending.restarted = true;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            match rx.recv_timeout(SETTLE) {
                Ok(next) => signal = next,
                Err(_) => break,
            }
        }
    }
}

impl Signal {
    /// `None` si le message ne change rien à ce qui est suivi.
    fn read(message: &zbus::Message, detail: Detail) -> Option<Self> {
        let header = message.header();
        let object = header.path()?.as_str();
        let interface = header.interface()?.as_str();
        let member = header.member()?.as_str();
        let body = message.body();
        match (interface, member) {
            ("org.freedesktop.DBus", "NameOwnerChanged") => {
                let (_, _, owner): (String, String, String) = body.deserialize().ok()?;
                Some(Self::Service {
                    running: !owner.is_empty(),
                })
            }
            (OBJECT_MANAGER, "InterfacesAdded" | "InterfacesRemoved") => {
                // Seul le premier argument, l'objet, est lu.
                let concerned = body
                    .deserialize::<zbus::Structure<'_>>()
                    .ok()
                    .and_then(|body| match body.fields().first() {
                        Some(Variant::ObjectPath(path)) => Some(path.to_string()),
                        _ => None,
                    });
                let is_job = concerned.is_some_and(|path| path.starts_with(JOBS));
                (!is_job).then_some(Self::Changed)
            }
            _ if object.starts_with(JOBS) => None,
            (PROPERTIES, "PropertiesChanged") => {
                let (changed, values, _): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                    body.deserialize().ok()?;
                match changed.as_str() {
                    IFACE_ATA | IFACE_NVME if detail == Detail::Volumes => None,
                    IFACE_FILESYSTEM if values.contains_key("MountPoints") => {
                        Some(Self::MountPoints {
                            object: object.to_string(),
                            mounted: !Props::new(&values).paths("MountPoints").is_empty(),
                        })
                    }
                    _ => Some(Self::Changed),
                }
            }
            _ => Some(Self::Changed),
        }
    }
}

/// Traduit les erreurs d'UDisks2 qui ont une cause simple.
fn explain(err: zbus::Error) -> anyhow::Error {
    let zbus::Error::MethodError(name, detail, _) = &err else {
        return err.into();
    };
    let text = match name.as_str().rsplit('.').next().unwrap_or_default() {
        "ServiceUnknown" | "SpawnServiceNotFound" => {
            "UDisks2 est absent : installez le paquet udisks2"
        }
        "NotAuthorized" | "NotAuthorizedCanObtain" => "autorisation refusée",
        "NotAuthorizedDismissed" => "authentification annulée",
        "DeviceBusy" => "le volume est occupé par un programme",
        "AlreadyMounted" => "le volume est déjà monté",
        "NotMounted" => "le volume n'est pas monté",
        "NotSupported" => "opération non prise en charge par ce disque",
        _ => match detail {
            Some(detail)
                if detail.contains("Incorrect passphrase")
                    || detail.contains("Failed to activate device: Operation not permitted") =>
            {
                "phrase secrète incorrecte"
            }
            Some(detail) => return anyhow!("{detail}"),
            None => return anyhow!("{name}"),
        },
    };
    anyhow!("{text}")
}
