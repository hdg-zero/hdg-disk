use std::path::PathBuf;

use hdg_disk_volumes::{DriveKind, StorageState};

use super::*;

fn filesystem(mounted: bool) -> VolumeContent {
    VolumeContent::Filesystem {
        mount_points: mounted
            .then(|| PathBuf::from("/run/media/cle"))
            .into_iter()
            .collect(),
        usage: None,
    }
}

fn volume(device: &str, partition: u64, label: &str, content: VolumeContent) -> Volume {
    Volume {
        object: format!("/blocks/{device}"),
        device: format!("/dev/{device}").into(),
        partition,
        label: Some(label.into()),
        uuid: Some(format!("UUID-{label}")),
        format: None,
        size: 1 << 30,
        read_only: false,
        system: false,
        auto: true,
        content,
    }
}

fn drive(object: &str, attached_at: u64, volumes: Vec<Volume>) -> Drive {
    Drive {
        object: object.into(),
        name: "Kingston DataTraveler".into(),
        device: None,
        kind: DriveKind::Usb,
        size: 1 << 30,
        removable: true,
        media_available: true,
        attached_at: (attached_at, attached_at),
        can_power_off: true,
        ejectable: false,
        smart: false,
        health: None,
        volumes,
    }
}

/// Clé à une partition, non montée.
fn stick(attached_at: u64) -> Drive {
    drive(
        "cle",
        attached_at,
        vec![volume("sdb1", 1, "PHOTOS", filesystem(false))],
    )
}

fn mounted_stick(attached_at: u64) -> Drive {
    drive(
        "cle",
        attached_at,
        vec![volume("sdb1", 1, "PHOTOS", filesystem(true))],
    )
}

fn update(drives: Vec<Drive>) -> Update {
    Update {
        state: StorageState {
            drives,
            other_volumes: Vec::new(),
        },
        ..Update::default()
    }
}

struct Agent {
    memory: Memory,
    settings: Settings,
}

impl Agent {
    /// Déjà démarré, sans aucun disque.
    fn started() -> Self {
        let mut agent = Self {
            memory: Memory::default(),
            settings: Settings::default(),
        };
        assert_eq!(agent.sees(vec![]), []);
        agent
    }

    fn sees(&mut self, drives: Vec<Drive>) -> Vec<Decision> {
        self.receives(&update(drives))
    }

    fn receives(&mut self, update: &Update) -> Vec<Decision> {
        self.memory.update(update, false, &self.settings)
    }
}

/// Étiquettes à monter et à signaler comme chiffrées, pour une seule arrivée.
fn arrival(decisions: &[Decision]) -> (Vec<&str>, Vec<&str>) {
    let [Decision::Arrived { mount, locked, .. }] = decisions else {
        panic!("une seule arrivée attendue : {decisions:?}");
    };
    (labels(mount), labels(locked))
}

fn labels(volumes: &[Volume]) -> Vec<&str> {
    volumes.iter().filter_map(|v| v.label.as_deref()).collect()
}

fn torn_out(decision: &Decision) -> Option<&str> {
    match decision {
        Decision::Left { torn_out, .. } => torn_out.as_deref(),
        other => panic!("départ attendu : {other:?}"),
    }
}

#[test]
fn a_new_volume_is_mounted_once() {
    let mut agent = Agent::started();
    let decisions = agent.sees(vec![stick(1)]);
    assert_eq!(arrival(&decisions), (vec!["PHOTOS"], vec![]));
    assert!(matches!(
        &decisions[..],
        [Decision::Arrived { name, ejectable: true, quiet: false, .. }] if name == "PHOTOS"
    ));
    // Tant que le montage n'est pas visible, ou s'il échoue, il n'est pas redemandé.
    assert_eq!(agent.sees(vec![stick(1)]), []);
}

#[test]
fn an_encrypted_volume_is_only_announced() {
    let mut agent = Agent::started();
    let locked = || {
        let content = VolumeContent::Encrypted { unlocked: None };
        drive("cle", 1, vec![volume("sdb1", 1, "COFFRE", content)])
    };
    let decisions = agent.sees(vec![locked()]);
    assert_eq!(arrival(&decisions), (vec![], vec!["COFFRE"]));

    // Déverrouillé par l'utilisateur, son contenu appartient à celui qui l'ouvre.
    let mut inner = volume("dm-1", 0, "Coffre", filesystem(false));
    inner.auto = false;
    let content = VolumeContent::Encrypted {
        unlocked: Some(Box::new(inner)),
    };
    let unlocked = drive("cle", 1, vec![volume("sdb1", 1, "COFFRE", content)]);
    assert_eq!(agent.sees(vec![unlocked]), []);
    assert_eq!(agent.sees(vec![locked()]), []);
}

#[test]
fn a_volume_mounted_elsewhere_is_left_alone() {
    let mut agent = Agent::started();
    assert_eq!(agent.sees(vec![mounted_stick(1)]), []);
    // Puis démonté par ce même programme.
    assert_eq!(agent.sees(vec![stick(1)]), []);
}

#[test]
fn a_volume_unmounted_on_purpose_stays_so() {
    let mut agent = Agent::started();
    agent.sees(vec![stick(1)]);
    agent.sees(vec![mounted_stick(1)]);
    assert_eq!(agent.sees(vec![stick(1)]), []);
}

#[test]
fn leaving_after_an_unmount_is_not_reported() {
    let mut agent = Agent::started();
    agent.sees(vec![mounted_stick(1)]);
    agent.sees(vec![stick(1)]);
    assert_eq!(torn_out(&agent.sees(vec![])[0]), None);
}

#[test]
fn an_unmount_and_removal_seen_together_are_not_reported() {
    let mut agent = Agent::started();
    agent.sees(vec![mounted_stick(1)]);
    let decisions = agent.receives(&Update {
        mounts: [("/blocks/sdb1".to_string(), false)].into(),
        ..update(vec![])
    });
    assert_eq!(torn_out(&decisions[0]), None);
}

#[test]
fn removing_a_mounted_volume_is_reported() {
    let mut agent = Agent::started();
    agent.sees(vec![mounted_stick(1)]);
    assert_eq!(torn_out(&agent.sees(vec![])[0]), Some("PHOTOS"));
    assert_eq!(agent.sees(vec![]), []);
}

#[test]
fn a_mount_and_removal_seen_together_are_reported() {
    let mut agent = Agent::started();
    agent.sees(vec![stick(1)]);
    let decisions = agent.receives(&Update {
        mounts: [("/blocks/sdb1".to_string(), true)].into(),
        ..update(vec![])
    });
    assert_eq!(torn_out(&decisions[0]), Some("PHOTOS"));
}

#[test]
fn removing_an_unlocked_and_mounted_volume_is_reported() {
    let mut agent = Agent::started();
    let mut inner = volume("dm-1", 0, "Coffre", filesystem(true));
    inner.auto = false;
    let content = VolumeContent::Encrypted {
        unlocked: Some(Box::new(inner)),
    };
    agent.sees(vec![drive(
        "cle",
        1,
        vec![volume("sdb1", 1, "COFFRE", content)],
    )]);
    assert_eq!(torn_out(&agent.sees(vec![])[0]), Some("COFFRE"));
}

#[test]
fn volumes_present_at_startup_are_mounted_quietly() {
    let mut memory = Memory::default();
    let decisions = memory.update(&update(vec![stick(1)]), false, &Settings::default());
    assert_eq!(arrival(&decisions).0, ["PHOTOS"]);
    assert!(matches!(
        decisions[..],
        [Decision::Arrived { quiet: true, .. }]
    ));
}

#[test]
fn a_quick_replug_is_a_new_attachment_under_any_device_name() {
    let mut agent = Agent::started();
    agent.sees(vec![mounted_stick(1)]);
    // Retrait et retour entre deux lectures : le disque n'a jamais semblé absent.
    let mut back = stick(2);
    back.volumes[0].device = "/dev/sdc1".into();
    back.volumes[0].object = "/blocks/sdc1".into();
    let decisions = agent.sees(vec![back]);
    assert_eq!(torn_out(&decisions[0]), Some("PHOTOS"));
    assert_eq!(arrival(&decisions[1..]).0, ["PHOTOS"]);
}

#[test]
fn another_disk_taking_the_same_device_name_is_mounted() {
    let mut agent = Agent::started();
    agent.sees(vec![stick(1)]);
    agent.sees(vec![]);
    let other = drive(
        "autre",
        2,
        vec![volume("sdb1", 1, "AUTRE", filesystem(false))],
    );
    assert_eq!(arrival(&agent.sees(vec![other])).0, ["AUTRE"]);
}

#[test]
fn a_renamed_device_is_the_same_volume() {
    let mut agent = Agent::started();
    agent.sees(vec![stick(1)]);
    let mut renamed = stick(1);
    renamed.volumes[0].device = "/dev/sdc1".into();
    renamed.volumes[0].object = "/blocks/sdc1".into();
    assert_eq!(agent.sees(vec![renamed]), []);
}

#[test]
fn a_card_swapped_in_the_same_reader_is_a_new_attachment() {
    let mut agent = Agent::started();
    agent.sees(vec![stick(1)]);
    let mut empty = stick(1);
    empty.media_available = false;
    empty.volumes.clear();
    assert_eq!(torn_out(&agent.sees(vec![empty])[0]), None);
    let mut card = stick(1);
    card.attached_at = (1, 5);
    assert_eq!(arrival(&agent.sees(vec![card])).0, ["PHOTOS"]);
}

#[test]
fn two_disks_at_once_give_two_arrivals() {
    let mut agent = Agent::started();
    let other = drive(
        "autre",
        1,
        vec![volume("sdc1", 1, "AUTRE", filesystem(false))],
    );
    let decisions = agent.sees(vec![stick(1), other]);
    assert_eq!(decisions.len(), 2);
    let ids: BTreeSet<_> = decisions
        .iter()
        .map(|decision| match decision {
            Decision::Arrived { attachment, .. } => *attachment,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(ids.len(), 2);
}

#[test]
fn partitions_of_a_disk_arrive_together_even_late() {
    let mut agent = Agent::started();
    let partition = |number: u64, label: &str| {
        volume(&format!("sdb{number}"), number, label, filesystem(false))
    };
    let first = drive("cle", 1, vec![partition(1, "A"), partition(2, "B")]);
    let decisions = agent.sees(vec![first.clone()]);
    assert_eq!(arrival(&decisions).0, ["A", "B"]);

    // La troisième, reconnue plus tard, rejoint le même branchement.
    let mut complete = first;
    complete.volumes.push(partition(3, "C"));
    let late = agent.sees(vec![complete]);
    assert_eq!(arrival(&late).0, ["C"]);
    let id = |decisions: &[Decision]| match decisions[0] {
        Decision::Arrived { attachment, .. } | Decision::Left { attachment, .. } => attachment,
    };
    assert_eq!(id(&decisions), id(&late));
}

#[test]
fn a_content_recognised_late_is_still_mounted() {
    let mut agent = Agent::started();
    let blank = drive("cle", 1, vec![volume("sdb1", 1, "", VolumeContent::Other)]);
    assert_eq!(agent.sees(vec![blank]), []);
    assert_eq!(arrival(&agent.sees(vec![stick(1)])).0, ["PHOTOS"]);
}

#[test]
fn nothing_is_mounted_while_the_session_is_locked() {
    let mut agent = Agent::started();
    let locked = |agent: &mut Agent, drives| {
        agent
            .memory
            .update(&update(drives), true, &agent.settings.clone())
    };
    assert_eq!(locked(&mut agent, vec![stick(1)]), []);
    let decisions = agent.sees(vec![stick(1)]);
    assert_eq!(arrival(&decisions).0, ["PHOTOS"]);
    assert!(matches!(
        decisions[..],
        [Decision::Arrived { quiet: false, .. }]
    ));

    // Retiré avant le déverrouillage : rien à monter.
    locked(&mut agent, vec![stick(2)]);
    locked(&mut agent, vec![]);
    assert_eq!(agent.sees(vec![]), []);
}

#[test]
fn internal_ignored_and_system_volumes_are_never_touched() {
    let settings = Settings {
        ignore: vec!["uuid-photos".into()],
        ..Settings::default()
    };
    let mut agent = Agent::started();

    let mut internal = stick(1);
    internal.volumes[0].auto = false;
    assert_eq!(agent.sees(vec![internal]), []);

    let mut forced = stick(2);
    forced.volumes[0].system = true;
    let decisions = agent.sees(vec![forced]);
    assert!(matches!(decisions[..], [Decision::Left { .. }]));

    // Système démarré depuis une clé : ses autres partitions ne sont pas pour l'utilisateur.
    let mut live = stick(3);
    let mut root = volume("sdb2", 2, "RACINE", filesystem(true));
    root.content = VolumeContent::Filesystem {
        mount_points: vec!["/".into()],
        usage: None,
    };
    live.volumes.push(root);
    let decisions = agent.sees(vec![live]);
    assert!(matches!(decisions[..], [Decision::Left { .. }]));

    agent.settings = settings;
    agent.sees(vec![]);
    assert_eq!(agent.sees(vec![mounted_stick(4)]), []);
    assert_eq!(torn_out(&agent.sees(vec![])[0]), None);
}

#[test]
fn without_automount_encrypted_volumes_are_still_announced() {
    let mut agent = Agent::started();
    agent.settings.automount = false;
    let mut mixed = stick(1);
    let content = VolumeContent::Encrypted { unlocked: None };
    mixed.volumes.push(volume("sdb2", 2, "COFFRE", content));
    let decisions = agent.sees(vec![mixed]);
    assert_eq!(arrival(&decisions), (vec![], vec!["COFFRE"]));
}

#[test]
fn a_restart_of_udisks_is_not_a_replug() {
    let mut agent = Agent::started();
    agent.sees(vec![mounted_stick(1)]);
    agent.sees(vec![stick(1)]);
    // UDisks2 recalcule la date de détection, à quelques microsecondes près.
    let decisions = agent.receives(&Update {
        restarted: true,
        ..update(vec![stick(7)])
    });
    assert_eq!(decisions, []);
    assert_eq!(agent.sees(vec![stick(7)]), []);
    assert_eq!(arrival(&agent.sees(vec![stick(8)])[1..]).0, ["PHOTOS"]);
}

#[test]
fn hostile_and_empty_labels_are_neutralised() {
    let mut agent = Agent::started();
    let mut hostile = stick(1);
    hostile.volumes[0].label = Some("\u{202e}<b>x</b>\n\u{7}".into());
    let decisions = agent.sees(vec![hostile]);
    assert!(matches!(
        &decisions[..],
        [Decision::Arrived { name, .. }] if name == "<b>x</b>"
    ));

    let mut unnamed = stick(2);
    unnamed.volumes[0].label = None;
    let decisions = agent.sees(vec![unnamed]);
    assert!(matches!(
        &decisions[1],
        Decision::Arrived { name, .. } if name == "Kingston DataTraveler"
    ));
}
