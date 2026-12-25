//! Notifications du bureau (`org.freedesktop.Notifications`), une au plus par branchement.

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::Result;
use futures_util::{StreamExt, stream};
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, Variant, block_on};

use crate::policy::AttachmentId;
use crate::text::{Action, Message, escape_markup};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Clé de l'action par défaut, déclenchée aussi par un clic sur la notification.
const DEFAULT_ACTION: &str = "default";
/// Un serveur bloqué ne doit pas bloquer les montages.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Ce que dit le serveur de notifications.
#[derive(Debug)]
pub enum Event {
    Invoked {
        id: u32,
        key: String,
    },
    Closed {
        id: u32,
    },
    /// Le serveur a démarré, s'est arrêté ou a été remplacé.
    Server {
        running: bool,
    },
}

pub struct Notifications {
    conn: Connection,
    /// `None` tant qu'aucun serveur n'a répondu.
    capabilities: Option<Capabilities>,
    shown: BTreeMap<AttachmentId, Shown>,
}

struct Capabilities {
    actions: bool,
    markup: bool,
}

struct Shown {
    message: Message,
    /// `None` si elle attend un serveur.
    id: Option<u32>,
}

impl Notifications {
    /// Transmet les événements du serveur à `tx`, qu'il soit déjà lancé ou non.
    pub fn connect<T>(conn: Connection, tx: Sender<T>) -> Result<Self>
    where
        T: From<Event> + Send + 'static,
    {
        let server = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .interface(SERVICE)
            .build()?;
        let owner = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")
            .interface("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .add_arg(SERVICE)
            .build()?;
        let mut signals = stream::select(
            block_on(MessageStream::for_match_rule(server, &conn, None))?,
            block_on(MessageStream::for_match_rule(owner, &conn, None))?,
        );
        std::thread::spawn(move || {
            while let Some(Ok(message)) = block_on(signals.next()) {
                if let Some(event) = Event::read(&message)
                    && tx.send(event.into()).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            conn,
            capabilities: None,
            shown: BTreeMap::new(),
        })
    }

    /// Affiche ce message à la place du précédent pour ce branchement.
    ///
    /// L'ancienne notification est fermée plutôt que remplacée : un remplacement met à jour
    /// l'historique sans réapparaître à l'écran dans plusieurs serveurs, dont Quickshell.
    pub fn show(&mut self, attachment: AttachmentId, message: Message) {
        self.close(attachment);
        let id = self.send(&message);
        self.shown.insert(attachment, Shown { message, id });
    }

    pub fn close(&mut self, attachment: AttachmentId) {
        if let Some(Shown { id: Some(id), .. }) = self.shown.remove(&attachment)
            && let Err(err) = self.call("CloseNotification", &(id,))
        {
            tracing::debug!("fermeture d'une notification : {err}");
        }
    }

    /// Action d'un bouton pressé. La notification est alors oubliée.
    pub fn take_action(&mut self, id: u32, key: &str) -> Option<(AttachmentId, Action)> {
        let attachment = self.attachment_of(id)?;
        let shown = self.shown.remove(&attachment)?;
        let index = match key {
            DEFAULT_ACTION => 0,
            _ => key.parse().ok()?,
        };
        let (_, action) = shown.message.buttons.into_iter().nth(index)?;
        Some((attachment, action))
    }

    pub fn forget(&mut self, id: u32) {
        if let Some(attachment) = self.attachment_of(id) {
            self.shown.remove(&attachment);
        }
    }

    /// Un nouveau serveur ne connaît pas les notifications de l'ancien, et attend les autres.
    pub fn server_changed(&mut self, running: bool) {
        self.capabilities = None;
        self.shown.retain(|_, shown| shown.id.is_none());
        if !running {
            return;
        }
        let mut waiting = std::mem::take(&mut self.shown);
        for shown in waiting.values_mut() {
            shown.id = self.send(&shown.message);
        }
        self.shown = waiting;
    }

    fn attachment_of(&self, id: u32) -> Option<AttachmentId> {
        self.shown
            .iter()
            .find(|(_, shown)| shown.id == Some(id))
            .map(|(attachment, _)| *attachment)
    }

    /// Numéro de la notification, ou `None` si aucun serveur ne l'a prise.
    fn send(&mut self, message: &Message) -> Option<u32> {
        match self.try_send(message) {
            Ok(id) => Some(id),
            Err(err) => {
                tracing::warn!("notification en attente d'un serveur : {err}");
                None
            }
        }
    }

    fn try_send(&mut self, message: &Message) -> zbus::Result<u32> {
        let capabilities = match &self.capabilities {
            Some(capabilities) => capabilities,
            None => {
                let reply = self.call("GetCapabilities", &())?;
                let names: Vec<String> = reply.body().deserialize()?;
                let has = |name: &str| names.iter().any(|known| known == name);
                self.capabilities.insert(Capabilities {
                    actions: has("actions"),
                    markup: has("body-markup"),
                })
            }
        };
        let body = if capabilities.markup {
            escape_markup(&message.body)
        } else {
            message.body.clone()
        };
        let mut actions = Vec::new();
        if capabilities.actions {
            for (index, (label, _)) in message.buttons.iter().enumerate() {
                actions.push(match index {
                    0 => DEFAULT_ACTION.to_string(),
                    _ => index.to_string(),
                });
                actions.push(label.clone());
            }
        }
        let hints: HashMap<&str, Variant<'_>> =
            HashMap::from([("desktop-entry", Variant::from("hdg-disk"))]);
        let reply = self.call(
            "Notify",
            &(
                "hdg-disk",
                0u32,
                message.icon,
                &message.title,
                &body,
                &actions,
                hints,
                -1i32,
            ),
        )?;
        reply.body().deserialize()
    }

    fn call<B>(&self, method: &str, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        block_on(
            self.conn
                .call_method(Some(SERVICE), PATH, Some(SERVICE), method, body),
        )
    }
}

impl Event {
    fn read(message: &zbus::Message) -> Option<Self> {
        let header = message.header();
        let body = message.body();
        match header.member()?.as_str() {
            "ActionInvoked" => {
                let (id, key) = body.deserialize().ok()?;
                Some(Self::Invoked { id, key })
            }
            "NotificationClosed" => {
                let (id, _): (u32, u32) = body.deserialize().ok()?;
                Some(Self::Closed { id })
            }
            "NameOwnerChanged" => {
                let (_, _, owner): (String, String, String) = body.deserialize().ok()?;
                Some(Self::Server {
                    running: !owner.is_empty(),
                })
            }
            _ => None,
        }
    }
}
