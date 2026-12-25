//! Ce que l'agent doit faire après un changement. Ni entrée-sortie, ni horloge, ni D-Bus.
//!
//! Un branchement est reconnu à l'objet du disque et à ses dates de détection, un volume à son
//! numéro de partition. `/dev/sdX` n'intervient pas : il change d'un branchement à l'autre, et peut
//! passer d'un disque à un autre.

use std::collections::{BTreeMap, BTreeSet};

use hdg_disk_volumes::{Drive, Update, Volume, VolumeContent};

use crate::settings::Settings;
use crate::text;

/// Désigne un branchement, et non un disque : le même disque rebranché en reçoit un autre.
pub type AttachmentId = u64;

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Des volumes sont apparus sur un disque.
    Arrived {
        attachment: AttachmentId,
        /// Nom à donner au disque dans une notification.
        name: String,
        ejectable: bool,
        mount: Vec<Volume>,
        /// Volumes chiffrés à signaler, jamais à ouvrir d'office.
        locked: Vec<Volume>,
        /// Présent au démarrage de l'agent : un montage réussi ne se notifie pas.
        quiet: bool,
    },
    /// Le disque n'est plus là.
    Left {
        attachment: AttachmentId,
        /// Nom du disque s'il est parti alors qu'un volume était encore monté.
        torn_out: Option<String>,
    },
}

/// Mémoire de l'agent. Un volume n'est traité qu'une fois par branchement : c'est ce qui empêche de
/// remonter un volume démonté volontairement et de réessayer un montage en échec.
#[derive(Debug, Default)]
pub struct Memory {
    started: bool,
    last_id: AttachmentId,
    /// Par objet D-Bus du disque.
    attachments: BTreeMap<String, Attachment>,
}

#[derive(Debug, Default)]
struct Attachment {
    id: AttachmentId,
    attached_at: (u64, u64),
    name: String,
    quiet: bool,
    handled: BTreeSet<u64>,
    /// Volumes suivis, par objet : vrai s'ils étaient montés au dernier état connu.
    volumes: BTreeMap<String, bool>,
}

impl Memory {
    /// Compare le nouvel état à ce qui est retenu, le retient à son tour et rend les actions.
    ///
    /// Session verrouillée, les volumes apparus restent en attente : rappeler cette fonction avec
    /// le même état au déverrouillage les traite.
    pub fn update(
        &mut self,
        update: &Update,
        session_locked: bool,
        settings: &Settings,
    ) -> Vec<Decision> {
        let present: BTreeMap<&str, &Drive> = update
            .state
            .drives
            .iter()
            .filter(|drive| drive.media_available)
            .map(|drive| (drive.object.as_str(), drive))
            .collect();

        let mut decisions: Vec<Decision> = self
            .attachments
            .extract_if(.., |object, attachment| {
                !present.get(object.as_str()).is_some_and(|drive| {
                    update.restarted || drive.attached_at == attachment.attached_at
                })
            })
            .map(|(_, attachment)| {
                let torn_out = attachment
                    .volumes
                    .iter()
                    .any(|(volume, mounted)| *update.mounts.get(volume).unwrap_or(mounted));
                Decision::Left {
                    attachment: attachment.id,
                    torn_out: torn_out.then_some(attachment.name),
                }
            })
            .collect();

        for (object, drive) in present {
            let attachment = self
                .attachments
                .entry(object.to_string())
                .or_insert_with(|| {
                    self.last_id += 1;
                    Attachment {
                        id: self.last_id,
                        quiet: !self.started,
                        ..Attachment::default()
                    }
                });
            attachment.attached_at = drive.attached_at;
            attachment.name = text::drive_name(drive);
            attachment.volumes = watched(drive, settings)
                .flat_map(Volume::with_contents)
                .map(|volume| (volume.object.clone(), !volume.mount_points().is_empty()))
                .collect();
            if !session_locked {
                decisions.extend(attachment.arrivals(drive, settings));
            }
        }
        self.started = true;
        decisions
    }

    /// Objet D-Bus du disque, tant qu'il reste branché.
    pub fn object(&self, id: AttachmentId) -> Option<&str> {
        self.attachments
            .iter()
            .find(|(_, attachment)| attachment.id == id)
            .map(|(object, _)| object.as_str())
    }
}

impl Attachment {
    fn arrivals(&mut self, drive: &Drive, settings: &Settings) -> Option<Decision> {
        let (mut mount, mut locked) = (Vec::new(), Vec::new());
        for volume in watched(drive, settings) {
            match &volume.content {
                VolumeContent::Filesystem { mount_points, .. } => {
                    let is_new = self.handled.insert(volume.partition);
                    if is_new && mount_points.is_empty() && settings.automount {
                        mount.push(volume.clone());
                    }
                }
                VolumeContent::Encrypted { unlocked } => {
                    if self.handled.insert(volume.partition) && unlocked.is_none() {
                        locked.push(volume.clone());
                    }
                }
                // Le contenu peut n'être reconnu qu'un instant après la partition.
                VolumeContent::Swap { .. } | VolumeContent::Other => {}
            }
        }
        if mount.is_empty() && locked.is_empty() {
            return None;
        }
        Some(Decision::Arrived {
            attachment: self.id,
            name: self.name.clone(),
            ejectable: drive.can_eject(),
            mount,
            locked,
            quiet: self.quiet,
        })
    }
}

/// Volumes dont l'agent s'occupe. Aucun sur un disque qui porte le système en marche.
///
/// Le contenu d'un conteneur chiffré n'y figure pas : il est monté par celui qui le déverrouille.
fn watched<'a>(drive: &'a Drive, settings: &'a Settings) -> impl Iterator<Item = &'a Volume> {
    let runs_the_system = drive
        .volumes
        .iter()
        .flat_map(Volume::with_contents)
        .any(Volume::is_critical);
    drive.volumes.iter().filter(move |volume| {
        !runs_the_system
            && volume.auto
            && !volume.system
            && !settings.ignores(volume.uuid.as_deref())
    })
}

#[cfg(test)]
mod tests;
