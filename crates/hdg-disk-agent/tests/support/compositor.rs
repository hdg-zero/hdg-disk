//! Faux compositeur Wayland, réduit à `hyprland-lock-notify-v1`.

use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use hdg_disk_agent::LockMonitor;
use wayland_server::backend::ClientData;
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

use protocol::hyprland_lock_notification_v1::{self, HyprlandLockNotificationV1};
use protocol::hyprland_lock_notifier_v1::{self, HyprlandLockNotifierV1};

#[allow(clippy::all, missing_docs)]
mod protocol {
    use wayland_server;

    pub mod __interfaces {
        wayland_scanner::generate_interfaces!("protocols/hyprland-lock-notify-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/hyprland-lock-notify-v1.xml");
}

#[derive(Default)]
struct State {
    notification: Option<HyprlandLockNotificationV1>,
}

struct Peer;
impl ClientData for Peer {}

pub struct Compositor {
    display: Arc<Mutex<(Display<State>, State)>>,
}

impl Compositor {
    pub fn start() -> Self {
        let display = Display::<State>::new().unwrap();
        display
            .handle()
            .create_global::<State, HyprlandLockNotifierV1, ()>(1, ());
        let display = Arc::new(Mutex::new((display, State::default())));
        let served = Arc::downgrade(&display);
        std::thread::spawn(move || {
            while let Some(shared) = served.upgrade() {
                let (display, state) = &mut *shared.lock().unwrap();
                display.dispatch_clients(state).unwrap();
                display.flush_clients().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        Self { display }
    }

    /// Connecte l'agent à ce compositeur.
    pub fn monitor(&self) -> LockMonitor {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.display
            .lock()
            .unwrap()
            .0
            .handle()
            .insert_client(theirs, Arc::new(Peer))
            .unwrap();
        let conn = wayland_client::Connection::from_socket(ours).unwrap();
        LockMonitor::with_connection(&conn).unwrap()
    }

    pub fn set_locked(&self, locked: bool) {
        let (display, state) = &mut *self.display.lock().unwrap();
        let notification = state.notification.as_ref().unwrap();
        if locked {
            notification.locked();
        } else {
            notification.unlocked();
        }
        display.flush_clients().unwrap();
    }
}

impl GlobalDispatch<HyprlandLockNotifierV1, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<HyprlandLockNotifierV1>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl Dispatch<HyprlandLockNotifierV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &HyprlandLockNotifierV1,
        request: hyprland_lock_notifier_v1::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let hyprland_lock_notifier_v1::Request::GetLockNotification { id } = request {
            state.notification = Some(init.init(id, ()));
        }
    }
}

impl Dispatch<HyprlandLockNotificationV1, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &HyprlandLockNotificationV1,
        _: hyprland_lock_notification_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
