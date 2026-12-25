//! L'agent entier, sur un bus privé : faux UDisks2, faux serveur de notifications et faux
//! compositeur. Aucun disque ni bureau requis, seulement `dbus-daemon`.

#[allow(dead_code)]
#[path = "../../hdg-disk-volumes/tests/support/mod.rs"]
mod udisks;

#[path = "support/compositor.rs"]
mod compositor;
#[path = "support/notifications.rs"]
mod notifications;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use hdg_disk_agent::{Environment, Launch, Settings};
use hdg_disk_volumes::Client;
use zbus::connection::Builder;
use zbus::{Connection, block_on};

use compositor::Compositor;
use notifications::{Server, Shown};
use udisks::{Stick, StickVolume, mount_status, plug, unplug};

const PATIENCE: Duration = Duration::from_secs(10);
/// Au-delà du délai de regroupement des signaux : ce qui n'est pas venu ne viendra pas.
const SILENCE: Duration = Duration::from_millis(1500);

struct Bus {
    daemon: Child,
    dir: tempfile::TempDir,
}

impl Bus {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--address"])
            .arg(format!("unix:path={}", dir.path().join("bus").display()))
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon est requis par ce test");
        let bus = Self { daemon, dir };
        wait_until("le bus", || bus.dir.path().join("bus").exists());
        bus
    }

    fn builder(&self) -> Builder<'static> {
        let address = format!("unix:path={}", self.dir.path().join("bus").display());
        Builder::address(address.as_str())
    }

    fn connect(&self) -> Connection {
        block_on(self.builder().build()).unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

struct Session {
    bus: Bus,
    mounts: tempfile::TempDir,
    udisks: Option<Connection>,
    launched: Option<Receiver<Launch>>,
    /// Résultat de l'agent, s'il s'arrête.
    ended: Option<Receiver<String>>,
}

impl Session {
    fn new() -> Self {
        let mut session = Self {
            bus: Bus::start(),
            mounts: tempfile::tempdir().unwrap(),
            udisks: None,
            launched: None,
            ended: None,
        };
        session.start_udisks();
        session
    }

    fn start_udisks(&mut self) {
        let builder = self.bus.builder().name("org.freedesktop.UDisks2");
        let builder = udisks::serve(builder, self.mounts.path()).unwrap();
        self.udisks = Some(block_on(builder.build()).unwrap());
    }

    fn start_agent(&mut self, settings: Settings, compositor: Option<&Compositor>) {
        let (launch, launched) = mpsc::channel();
        let (end, ended) = mpsc::channel();
        let client = Client::with_connection(self.bus.connect());
        let session = settings.notifications.then(|| self.bus.connect());
        let lock = compositor.map(Compositor::monitor);
        std::thread::spawn(move || {
            let environment = Environment {
                client,
                session,
                lock,
                launch: Box::new(move |request| Ok(launch.send(request)?)),
            };
            let err = hdg_disk_agent::run(settings, environment).unwrap_err();
            let _ = end.send(format!("{err:#}"));
        });
        self.launched = Some(launched);
        self.ended = Some(ended);
        // La clé présente dès le départ est montée : l'agent est prêt.
        self.wait_mounted("sdb1", true);
    }

    fn udisks(&self) -> &Connection {
        self.udisks.as_ref().unwrap()
    }

    fn plug(&self, stick: &Stick, detected: u64) {
        let server = self.udisks().object_server();
        block_on(plug(server, stick, detected, self.mounts.path())).unwrap();
    }

    fn unplug(&self, stick: &Stick) {
        block_on(unplug(self.udisks().object_server(), stick)).unwrap();
    }

    fn is_mounted(&self, block: &str) -> bool {
        block_on(mount_status(self.udisks().object_server(), block)).is_ok_and(|(on, _)| on)
    }

    fn wait_mounted(&self, block: &str, expected: bool) {
        wait_until(block, || self.is_mounted(block) == expected);
    }

    fn path(&self, block: &str) -> String {
        self.mounts.path().join(block).display().to_string()
    }

    /// Volume vu par un autre programme que l'agent.
    fn unmount(&self, query: &str) {
        let client = Client::with_connection(self.bus.connect());
        let state = client.state().unwrap();
        client.unmount(state.find_volume(query).unwrap()).unwrap();
    }
}

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !ready() {
        assert!(Instant::now() < deadline, "délai dépassé : {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn stick(device: &'static str, blocks: &[&'static str], labels: &[&str]) -> Stick {
    Stick {
        device,
        blocks: blocks.to_vec(),
        volumes: labels
            .iter()
            .map(|label| StickVolume {
                format: "vfat",
                label: label.to_string(),
                failure: None,
            })
            .collect(),
    }
}

fn usb() -> Stick {
    stick("sdc", &["sdc1"], &["VACANCES"])
}

fn next(server: &Server) -> Shown {
    server.shown.recv_timeout(PATIENCE).unwrap()
}

fn assert_silent(server: &Server) {
    let extra = server.shown.recv_timeout(SILENCE);
    assert_eq!(extra, Err(RecvTimeoutError::Timeout));
}

#[test]
fn plugging_mounts_then_opens_and_ejects_on_demand() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions", "body"]);
    session.start_agent(Settings::default(), None);

    session.plug(&usb(), 2);
    let shown = next(&server);
    // Rien n'a été dit de la clé présente au démarrage, ni de son volume chiffré.
    assert_eq!(shown.title, "VACANCES");
    assert!(shown.body.contains("libres sur"), "{}", shown.body);
    assert_eq!(shown.actions, ["default", "Ouvrir", "1", "Éjecter"]);
    let status = mount_status(session.udisks().object_server(), "sdc1");
    assert_eq!(block_on(status).unwrap(), (true, true));
    assert!(!session.is_mounted("sda1"), "disque interne");

    server.press(shown.id, "default");
    let opened = session.launched.as_ref().unwrap().recv_timeout(PATIENCE);
    assert_eq!(opened, Ok(Launch::Folder(session.path("sdc1").into())));

    // La notification a servi : un démontage volontaire n'en crée pas d'autre et reste en l'état.
    session.unmount("VACANCES");
    assert_silent(&server);
    assert!(!session.is_mounted("sdc1"));

    session.unplug(&usb());
    session.plug(&usb(), 3);
    let shown = next(&server);
    server.press(shown.id, "1");
    assert_eq!(next(&server).title, "Vous pouvez retirer VACANCES");
    assert!(!session.is_mounted("sdc1"));
    // Le départ du disque ne ferme pas ce message et n'est pas pris pour un arrachage.
    assert_silent(&server);
    assert!(server.is_open(server.last_id()));
}

#[test]
fn a_busy_volume_names_the_program_that_holds_it() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    session.start_agent(Settings::default(), None);
    session.plug(&usb(), 2);
    let shown = next(&server);

    // Ce fichier fait échouer le faux démontage, et ce test le tient ouvert.
    let path = Path::new(&session.path("sdc1")).join("occupe");
    let held = std::fs::File::create(&path).unwrap();
    server.press(shown.id, "1");
    let refused = next(&server);
    assert_eq!(refused.title, "VACANCES ne peut pas être éjecté");
    let pid = format!("({})", std::process::id());
    assert!(refused.body.starts_with("Utilisé par "), "{}", refused.body);
    assert!(refused.body.contains(&pid), "{}", refused.body);
    assert!(session.is_mounted("sdc1"));

    drop(held);
    std::fs::remove_file(path).unwrap();
    server.press(refused.id, "default");
    assert_eq!(next(&server).title, "Vous pouvez retirer VACANCES");
}

#[test]
fn tearing_out_and_failing_are_reported_once() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    session.start_agent(Settings::default(), None);

    session.plug(&usb(), 2);
    let shown = next(&server);
    session.unplug(&usb());
    let warning = next(&server);
    assert_eq!(warning.title, "VACANCES a été retiré sans éjection");
    assert!(!server.is_open(shown.id), "bouton « Ouvrir » sans disque");

    // Échec : une notification avec la cause, sans nouvelle tentative.
    let mut broken = usb();
    broken.volumes[0].failure = Some("wrong fs type");
    session.plug(&broken, 3);
    let failed = next(&server);
    assert_eq!(failed.title, "VACANCES");
    assert_eq!(failed.body, "Montage impossible, wrong fs type");
    assert_eq!(failed.actions, ["default", "Éjecter"]);
    assert_silent(&server);
    session.unplug(&broken);
    assert_silent(&server);
}

#[test]
fn a_disk_gives_one_notification_and_two_disks_give_two() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    session.start_agent(Settings::default(), None);

    let mut several = stick("sdc", &["sdc1", "sdc2", "sdc3"], &["UN", "DEUX", "COFFRE"]);
    several.volumes[2].format = "crypto_LUKS";
    session.plug(&several, 2);
    session.plug(&stick("sdd", &["sdd1"], &["AUTRE"]), 2);
    let mut shown = [next(&server), next(&server)];
    shown.sort_by(|a, b| a.title.cmp(&b.title));
    assert_eq!(shown[0].title, "AUTRE");
    assert_eq!(shown[1].title, "SanDisk Ultra");
    let lines: Vec<_> = shown[1].body.lines().collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[2], "COFFRE : chiffré, verrouillé");
    assert_eq!(
        shown[1].actions[4..],
        ["2", "Déverrouiller", "3", "Éjecter"]
    );
    assert_silent(&server);

    server.press(shown[1].id, "2");
    let launched = session.launched.as_ref().unwrap().recv_timeout(PATIENCE);
    assert_eq!(launched, Ok(Launch::Unlock("/dev/sdc3".into())));
}

#[test]
fn markup_is_escaped_only_for_servers_that_render_it() {
    let label = "<b>A&B</b>\u{202e}";
    for (capabilities, expected) in [
        (&["body-markup"][..], "&lt;b&gt;A&amp;B&lt;/b&gt; : "),
        (&["body"][..], "<b>A&B</b> : "),
    ] {
        let mut session = Session::new();
        let server = Server::start(session.bus.builder(), capabilities);
        session.start_agent(Settings::default(), None);
        session.plug(&stick("sdc", &["sdc1", "sdc2"], &[label, ""]), 2);
        let shown = next(&server);
        assert!(shown.body.starts_with(expected), "{}", shown.body);
        assert!(
            shown.body.contains("\nVolume sans nom : "),
            "{}",
            shown.body
        );
        // Aucun bouton si le serveur ne sait pas les afficher.
        assert_eq!(shown.actions, [""; 0]);
    }
}

#[test]
fn a_late_or_restarted_notification_server_gets_what_it_missed() {
    let mut session = Session::new();
    session.start_agent(Settings::default(), None);
    session.plug(&usb(), 2);
    session.wait_mounted("sdc1", true);
    std::thread::sleep(Duration::from_millis(300));

    let server = Server::start(session.bus.builder(), &["actions"]);
    assert_eq!(next(&server).title, "VACANCES");
    drop(server);

    // Déjà vue : le serveur suivant ne la répète pas, mais reçoit les nouvelles.
    let server = Server::start(session.bus.builder(), &["actions"]);
    assert_silent(&server);
    session.unplug(&usb());
    assert_eq!(next(&server).title, "VACANCES a été retiré sans éjection");
}

#[test]
fn a_restart_of_udisks_neither_remounts_nor_stops_the_agent() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    session.start_agent(Settings::default(), None);
    session.unmount("PHOTOS");

    session.udisks = None;
    std::thread::sleep(Duration::from_millis(500));
    session.start_udisks();
    assert_silent(&server);
    assert!(!session.is_mounted("sdb1"), "démonté volontairement");

    session.plug(&usb(), 2);
    assert_eq!(next(&server).title, "VACANCES");
}

#[test]
fn a_locked_session_mounts_nothing_until_unlocked() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    let compositor = Compositor::start();
    session.start_agent(Settings::default(), Some(&compositor));

    compositor.set_locked(true);
    std::thread::sleep(Duration::from_millis(100));
    session.plug(&usb(), 2);
    assert_silent(&server);
    assert!(!session.is_mounted("sdc1"));

    compositor.set_locked(false);
    assert_eq!(next(&server).title, "VACANCES");
    assert!(session.is_mounted("sdc1"));
}

#[test]
fn settings_are_followed() {
    let mut session = Session::new();
    let server = Server::start(session.bus.builder(), &["actions"]);
    let settings = Settings {
        notifications: false,
        ..Settings::default()
    };
    session.start_agent(settings, None);
    session.plug(&usb(), 2);
    session.wait_mounted("sdc1", true);
    assert_silent(&server);
}

#[test]
fn losing_the_bus_ends_the_agent_with_an_error() {
    let mut session = Session::new();
    session.start_agent(Settings::default(), None);
    session.bus.daemon.kill().unwrap();
    let ended = session.ended.as_ref().unwrap().recv_timeout(PATIENCE);
    assert!(ended.unwrap().contains("perdue"));
}
