//! Faux serveur `org.freedesktop.Notifications`.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use zbus::connection::Builder;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, OwnedVariant, block_on, interface};

const PATH: &str = "/org/freedesktop/Notifications";

#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: u32,
    pub title: String,
    pub body: String,
    pub actions: Vec<String>,
}

struct Service {
    capabilities: Vec<String>,
    last_id: u32,
    open: Arc<Mutex<HashSet<u32>>>,
    tx: Sender<Shown>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    fn get_capabilities(&self) -> Vec<String> {
        self.capabilities.clone()
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &mut self,
        _app: &str,
        _replaces: u32,
        _icon: &str,
        title: String,
        body: String,
        actions: Vec<String>,
        _hints: HashMap<String, OwnedVariant>,
        _timeout: i32,
    ) -> u32 {
        self.last_id += 1;
        self.open.lock().unwrap().insert(self.last_id);
        let _ = self.tx.send(Shown {
            id: self.last_id,
            title,
            body,
            actions,
        });
        self.last_id
    }

    async fn close_notification(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        id: u32,
    ) -> zbus::fdo::Result<()> {
        self.open.lock().unwrap().remove(&id);
        Self::notification_closed(&emitter, id, 3).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;
}

pub struct Server {
    pub shown: Receiver<Shown>,
    open: Arc<Mutex<HashSet<u32>>>,
    conn: Connection,
}

impl Server {
    pub fn start(builder: Builder<'static>, capabilities: &[&str]) -> Self {
        let (tx, shown) = mpsc::channel();
        let open = Arc::default();
        let service = Service {
            capabilities: capabilities.iter().map(ToString::to_string).collect(),
            last_id: 0,
            open: Arc::clone(&open),
            tx,
        };
        let builder = builder
            .name("org.freedesktop.Notifications")
            .serve_at(PATH, service);
        let conn = block_on(builder.build()).unwrap();
        Self { shown, open, conn }
    }

    /// Presse un bouton, ce qui ferme la notification.
    pub fn press(&self, id: u32, key: &str) {
        self.open.lock().unwrap().remove(&id);
        block_on(async {
            let emitter = SignalEmitter::new(&self.conn, PATH).unwrap();
            Service::action_invoked(&emitter, id, key).await.unwrap();
            Service::notification_closed(&emitter, id, 2).await.unwrap();
        });
    }

    pub fn is_open(&self, id: u32) -> bool {
        self.open.lock().unwrap().contains(&id)
    }

    pub fn last_id(&self) -> u32 {
        self.open.lock().unwrap().iter().copied().max().unwrap_or(0)
    }
}
