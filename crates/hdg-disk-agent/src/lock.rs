//! Verrouillage de la session, par le protocole Wayland `hyprland-lock-notify-v1`.
//!
//! `LockedHint` de logind ne convient pas : ni hyprlock, ni hypridle, ni Hyprland ne le tiennent à
//! jour. Le compositeur, lui, connaît l'état réel, quel que soit le programme de verrouillage.

use anyhow::{Context, Result};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};

use protocol::hyprland_lock_notification_v1::{Event, HyprlandLockNotificationV1};
use protocol::hyprland_lock_notifier_v1::HyprlandLockNotifierV1;

#[allow(clippy::all, missing_docs)]
mod protocol {
    use wayland_client;

    pub mod __interfaces {
        wayland_scanner::generate_interfaces!("protocols/hyprland-lock-notify-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/hyprland-lock-notify-v1.xml");
}

/// Suit l'état du verrou.
pub struct LockMonitor {
    queue: EventQueue<State>,
    state: State,
}

#[derive(Default)]
struct State {
    locked: bool,
}

impl LockMonitor {
    pub fn connect() -> Result<Self> {
        let conn = Connection::connect_to_env().context("aucun compositeur Wayland")?;
        Self::with_connection(&conn)
    }

    pub fn with_connection(conn: &Connection) -> Result<Self> {
        let (globals, mut queue) = registry_queue_init::<State>(conn)?;
        let handle = queue.handle();
        let notifier: HyprlandLockNotifierV1 = globals
            .bind(&handle, 1..=1, ())
            .context("le compositeur n'annonce pas le verrouillage (hyprland-lock-notify-v1)")?;
        notifier.get_lock_notification(&handle, ());
        let mut state = State::default();
        // Une session déjà verrouillée est annoncée aussitôt.
        queue.roundtrip(&mut state)?;
        Ok(Self { queue, state })
    }

    pub fn is_locked(&self) -> bool {
        self.state.locked
    }

    /// Attend le prochain changement, sans réveil d'ici là.
    pub fn wait(&mut self) -> Result<bool> {
        let before = self.state.locked;
        while self.state.locked == before {
            self.queue
                .blocking_dispatch(&mut self.state)
                .context("connexion au compositeur perdue")?;
        }
        Ok(self.state.locked)
    }
}

impl Dispatch<HyprlandLockNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &HyprlandLockNotificationV1,
        event: Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Event::Locked => state.locked = true,
            Event::Unlocked => state.locked = false,
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: HyprlandLockNotifierV1);
