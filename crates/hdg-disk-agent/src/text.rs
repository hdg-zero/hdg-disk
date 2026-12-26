//! Textes des notifications. Une étiquette, un nom de modèle ou un message d'erreur peuvent venir
//! du disque branché : ils sont nettoyés ici, et leur balisage échappé à l'envoi.

use std::path::PathBuf;

use hdg_disk_core::format_bytes;
use hdg_disk_volumes::{Drive, Usage, Volume, VolumeContent};

/// Au-delà, une étiquette ou une erreur est coupée.
const MAX_NAME: usize = 64;
const MAX_ERROR: usize = 240;
/// Boutons « Ouvrir » d'un disque à plusieurs volumes. Tous restent listés dans le texte.
const MAX_OPEN_BUTTONS: usize = 3;

/// Ce que déclenche un bouton.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Open(PathBuf),
    /// Périphérique du volume chiffré.
    Unlock(PathBuf),
    Eject,
}

/// Notification en texte brut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub icon: &'static str,
    pub title: String,
    pub body: String,
    pub buttons: Vec<(String, Action)>,
}

/// Ce qui est arrivé aux volumes d'un branchement, réuni en une seule notification.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub name: String,
    pub ejectable: bool,
    pub mounted: Vec<Mounted>,
    pub locked: Vec<Volume>,
    /// Nom du volume et cause.
    pub failed: Vec<(String, String)>,
    /// Présent au démarrage de l'agent : seuls les échecs sont signalés.
    pub quiet: bool,
    /// La notification affichée est celle de ce rapport.
    pub shown: bool,
}

#[derive(Debug, Clone)]
pub struct Mounted {
    pub object: String,
    pub name: String,
    pub path: PathBuf,
    pub usage: Option<Usage>,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        self.mounted.is_empty() && self.locked.is_empty() && self.failed.is_empty()
    }

    pub fn message(&self) -> Message {
        let mut lines: Vec<(String, String)> = Vec::new();
        for volume in &self.mounted {
            let status = volume.usage.map_or("monté".into(), |usage| {
                format!(
                    "{} libres sur {}",
                    format_bytes(usage.available),
                    format_bytes(usage.total)
                )
            });
            lines.push((volume.name.clone(), status));
        }
        for volume in &self.locked {
            lines.push((volume_name(volume), "chiffré, verrouillé".into()));
        }
        for (name, cause) in &self.failed {
            lines.push((name.clone(), format!("montage impossible, {cause}")));
        }
        // Le titre nomme déjà un volume seul.
        let (title, body) = match &lines[..] {
            [(name, status)] => (name.clone(), capitalized(status)),
            _ => {
                let lines: Vec<_> = lines
                    .iter()
                    .map(|(name, status)| format!("{name} : {status}"))
                    .collect();
                (self.name.clone(), lines.join("\n"))
            }
        };

        let mut buttons = Vec::new();
        for volume in self.mounted.iter().take(MAX_OPEN_BUTTONS) {
            let label = match self.mounted.len() {
                1 => "Ouvrir".into(),
                _ => format!("Ouvrir {}", volume.name),
            };
            buttons.push((label, Action::Open(volume.path.clone())));
        }
        if let Some(volume) = self.locked.first() {
            let action = Action::Unlock(volume.device.clone());
            buttons.push(("Déverrouiller".into(), action));
        }
        if self.ejectable {
            buttons.push(("Éjecter".into(), Action::Eject));
        }
        Message {
            icon: if self.failed.is_empty() {
                "drive-removable-media"
            } else {
                "dialog-warning"
            },
            title,
            body,
            buttons,
        }
    }
}

pub fn ejected(name: &str) -> Message {
    Message {
        icon: "media-eject",
        title: format!("Vous pouvez retirer {name}"),
        body: String::new(),
        buttons: Vec::new(),
    }
}

/// `cause` nomme le programme qui retient le volume quand il est connu.
pub fn eject_refused(name: &str, cause: &str) -> Message {
    Message {
        icon: "dialog-warning",
        title: format!("{name} ne peut pas être éjecté"),
        body: capitalized(cause),
        buttons: vec![("Éjecter".into(), Action::Eject)],
    }
}

pub fn torn_out(name: &str) -> Message {
    Message {
        icon: "dialog-warning",
        title: format!("{name} a été retiré sans éjection"),
        body: "Un volume était encore monté : des données ont pu être perdues.".into(),
        buttons: Vec::new(),
    }
}

pub fn launch_failed(cause: &str) -> Message {
    Message {
        icon: "dialog-warning",
        title: "Ouverture impossible".into(),
        body: cause.into(),
        buttons: Vec::new(),
    }
}

/// Cause première d'une erreur : le contexte répéterait le titre de la notification.
pub fn cause(err: &anyhow::Error) -> String {
    clean(&err.root_cause().to_string(), MAX_ERROR)
}

/// Étiquette du volume seul, sinon nom du disque.
pub fn drive_name(drive: &Drive) -> String {
    if let [volume] = &drive.volumes[..]
        && let Some(label) = label(volume)
    {
        return label;
    }
    Some(clean(&drive.name, MAX_NAME))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Disque sans nom".into())
}

pub fn volume_name(volume: &Volume) -> String {
    label(volume).unwrap_or_else(|| {
        match volume.content {
            VolumeContent::Encrypted { .. } => "Volume chiffré",
            _ => "Volume sans nom",
        }
        .into()
    })
}

fn label(volume: &Volume) -> Option<String> {
    let label = clean(volume.label.as_deref()?, MAX_NAME);
    (!label.is_empty()).then_some(label)
}

/// Une seule ligne, sans caractère de contrôle, invisible ou changeant le sens d'écriture : ils
/// permettraient à une étiquette de se faire passer pour un autre texte.
fn clean(text: &str, max: usize) -> String {
    let visible = text.chars().map(|c| match c {
        c if c.is_control() || c.is_whitespace() => ' ',
        '\u{ad}'
        | '\u{61c}'
        | '\u{115f}'..='\u{1160}'
        | '\u{180e}'
        | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}'
        | '\u{3164}'
        | '\u{feff}'
        | '\u{fff9}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e007f}' => ' ',
        c => c,
    });
    let line = visible.collect::<String>();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

/// À n'appliquer que si le serveur annonce `body-markup` : les autres afficheraient les entités.
pub fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_cannot_forge_a_notification() {
        assert_eq!(clean("a\n\u{1b}[31mb\u{202e}c", 64), "a [31mb c");
        assert_eq!(clean("\u{200b} \n", 64), "");
        assert_eq!(clean(&"x".repeat(80), 64), format!("{}…", "x".repeat(64)));
        assert_eq!(clean("été 2026", 64), "été 2026");
    }

    #[test]
    fn markup_is_escaped() {
        assert_eq!(escape_markup("<b>A&B</b>"), "&lt;b&gt;A&amp;B&lt;/b&gt;");
    }

    fn mounted(name: &str) -> Mounted {
        Mounted {
            object: name.into(),
            name: name.into(),
            path: format!("/run/media/{name}").into(),
            usage: Some(Usage {
                used: 0,
                total: 2 << 30,
                available: 1 << 30,
            }),
        }
    }

    #[test]
    fn one_volume_is_the_title_and_several_are_listed() {
        let mut report = Report {
            name: "Kingston DataTraveler".into(),
            ejectable: true,
            mounted: vec![mounted("PHOTOS")],
            ..Report::default()
        };
        let message = report.message();
        assert_eq!(message.title, "PHOTOS");
        assert_eq!(message.body, "1.00 Gio libres sur 2.00 Gio");
        let labels = |message: &Message| -> Vec<String> {
            message
                .buttons
                .iter()
                .map(|(label, _)| label.clone())
                .collect()
        };
        assert_eq!(labels(&message), ["Ouvrir", "Éjecter"]);

        report.mounted.push(mounted("ARCHIVES"));
        report.failed.push(("VIEUX".into(), "type inconnu".into()));
        let message = report.message();
        assert_eq!(message.title, "Kingston DataTraveler");
        assert_eq!(
            message.body,
            "PHOTOS : 1.00 Gio libres sur 2.00 Gio\n\
             ARCHIVES : 1.00 Gio libres sur 2.00 Gio\n\
             VIEUX : montage impossible, type inconnu"
        );
        assert_eq!(
            labels(&message),
            ["Ouvrir PHOTOS", "Ouvrir ARCHIVES", "Éjecter"]
        );
    }
}
