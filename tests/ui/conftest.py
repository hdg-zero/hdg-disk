"""La vraie fenêtre, dans un compositeur sans écran, devant un petit dossier personnel et des disques simulés."""

import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
BIN = Path(os.environ.get("HDG_DISK_BIN", ROOT / "target/debug"))
GUI, CLI = BIN / "hdg-disk-gui", BIN / "hdg-disk"
CAPTURES = Path(os.environ.get("CAPTURES", ROOT / "target/captures"))
MOUSE = ROOT / "target/ui/souris"
ERRORS = re.compile(r"ERROR|TypeError|ReferenceError|Unable to assign|Binding loop|Cannot|is not a type|recursive")
# Le balisage et les sauts de ligne sont permis dans un nom de fichier.
STRANGE = "<b>notes<br>\n.txt"
# Écran simulé, celui d'une fenêtre en plein écran.
SCREEN = (1920, 1168)
MIB = 1 << 20


def until(check, within=10, what="résultat"):
    end = time.monotonic() + within
    while time.monotonic() < end:
        if found := check():
            return found
        time.sleep(0.04)
    raise AssertionError(f"délai dépassé : {what}")


def build_mouse():
    source = ROOT / "tests/ui/souris.c"
    if MOUSE.exists() and MOUSE.stat().st_mtime >= source.stat().st_mtime:
        return
    folder = subprocess.check_output(["pkg-config", "--variable=pkgdatadir", "wlr-protocols"], text=True).strip()
    protocol = f"{folder}/unstable/wlr-virtual-pointer-unstable-v1.xml"
    header = MOUSE.parent / "wlr-virtual-pointer-unstable-v1-client-protocol.h"
    code = MOUSE.parent / "wlr-virtual-pointer.c"
    MOUSE.parent.mkdir(parents=True, exist_ok=True)
    subprocess.check_call(["wayland-scanner", "client-header", protocol, header])
    subprocess.check_call(["wayland-scanner", "private-code", protocol, code])
    flags = subprocess.check_output(["pkg-config", "--cflags", "--libs", "wayland-client"], text=True).split()
    # Compilée à part puis renommée : les fichiers d'essais tournent en parallèle.
    built = MOUSE.with_suffix(f".{os.getpid()}")
    subprocess.check_call(["cc", "-std=gnu11", "-Wall", "-O1", "-o", built, source, code, f"-I{MOUSE.parent}", *flags])
    built.rename(MOUSE)


def write(path, size):
    """Fichier dont l'espace est réservé, sans rien écrire."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as file:
        if size:
            os.posix_fallocate(file.fileno(), 0, size)


def furnish(home):
    write(home / "Projets/appli/Cargo.toml", 100)
    write(home / "Projets/appli/src/main.rs", 4096)
    write(home / "Projets/appli/target/debug/deps/lib.rlib", 24 * MIB)
    write(home / "Images/photo.jpg", 12 * MIB)
    write(home / "Images/2026/plage.jpg", 6 * MIB)
    write(home / "Documents" / STRANGE, 3 * MIB)
    write(home / "Documents/rapport.odt", 2 * MIB)
    write(home / ".cache/pip/http/paquet", 5 * MIB)
    write(home / ".ssh/id_ed25519", 4096)


class Desk:
    """Bureau sans écran : sway, la fenêtre, un clavier et une souris."""

    def __init__(self, folder, size):
        self.folder = folder
        self.size = size
        self.home = folder / "home"
        furnish(self.home)
        # Le chemin d'un socket est limité à 107 caractères.
        self.run_folder = Path(tempfile.mkdtemp(prefix="hdg-"))
        self.processes = []
        self.log = folder / "fenetre.log"
        self.trace = folder / "etat.jsonl"
        self.window = None
        self.seen = set()
        keep = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "WAYLAND", "DISPLAY", "HDG_DISK", "DBUS"))}
        self.env = keep | {
            "HOME": str(self.home),
            "XDG_RUNTIME_DIR": str(self.run_folder),
            "LC_ALL": "C.UTF-8",
            "WLR_BACKENDS": "headless",
            "WLR_RENDERER": "pixman",
            "WLR_LIBINPUT_NO_DEVICES": "1",
            "LIBGL_ALWAYS_SOFTWARE": "1",
            "QT_QUICK_BACKEND": os.environ.get("QT_QUICK_BACKEND", "software"),
            "QT_QPA_PLATFORM": "wayland",
            "HDG_DISK_UI": str(ROOT / "ui"),
            # Tout appel au bus de session échouerait ici aussi, mais sans attendre.
            "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nonexistent",
        }
        self._disks()
        self._compositor()

    # --- Décor ---------------------------------------------------------------------------

    def start(self, name, command, **options):
        log = open(self.folder / f"{name}.log", "ab")
        process = subprocess.Popen(command, env=self.env, **({"stdout": log, "stderr": log} | options))
        self.processes.append(process)
        return process

    def _disks(self):
        script = 'echo "$DBUS_SYSTEM_BUS_ADDRESS"; exec sleep infinity'
        outside = self.env | {"HOME": os.environ.get("HOME", "/root")}
        demo = subprocess.Popen(
            [ROOT / "scripts/demo-volumes.sh", "sh", "-c", script],
            env=outside, text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, start_new_session=True,
        )
        self.demo = demo
        self.env["DBUS_SYSTEM_BUS_ADDRESS"] = demo.stdout.readline().strip()
        assert self.env["DBUS_SYSTEM_BUS_ADDRESS"], "disques simulés absents"

    def _compositor(self):
        config = self.folder / "sway.conf"
        config.write_text(
            f"output HEADLESS-1 resolution {SCREEN[0]}x{SCREEN[1]}\ndefault_border none\nfocus_follows_mouse no\n"
            f'for_window [app_id="hdg-disk"] floating enable, resize set {self.size[0]} {self.size[1]}, move position 0 0\n'
        )
        # Le paquet donne à sway une capacité que les conteneurs refusent ; une copie ne l'a pas.
        sway = shutil.copy(shutil.which("sway"), self.folder / "sway")
        self.start("sway", [str(sway), "-c", str(config)])
        until(lambda: list(self.run_folder.glob("wayland-?")), what="compositeur")
        self.env["WAYLAND_DISPLAY"] = next(self.run_folder.glob("wayland-?")).name
        self.env["SWAYSOCK"] = str(until(lambda: list(self.run_folder.glob("sway-ipc*")), what="commandes de sway")[0])
        # Clavier et souris restent branchés : leur départ retirerait le focus à la fenêtre.
        self.start("clavier", ["wtype", "-s", "600000"])
        self.pointer = self.start(
            "souris", [MOUSE, *map(str, SCREEN)], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
        )
        assert self.pointer.stdout.readline() == "prête\n"

    def close(self):
        for process in [self.window, *reversed(self.processes)]:
            if process and process.poll() is None:
                process.kill()
                process.wait()
        # Le script arrête lui-même le bus et le faux UDisks2 quand sa commande se termine.
        subprocess.run(["pkill", "-P", str(self.demo.pid), "sleep"], check=False)
        self.demo.wait(5)
        shutil.rmtree(self.run_folder, ignore_errors=True)

    # --- Fenêtre ---------------------------------------------------------------------------

    def open(self, *arguments, program=GUI, watched=True, scanned=True):
        """Ouvre la fenêtre. `watched` copie dans un fichier l'état que le pont lui envoie."""
        command = [program, *arguments]
        env = dict(self.env)
        if watched:
            # Le lancement ordinaire désigne le programme lui-même comme pont : on l'intercale ici.
            spy = self.folder / "pont"
            spy.write_text(f'#!/bin/sh\n"{GUI}" "$@" | tee -a "{self.trace}"\n')
            spy.chmod(0o755)
            env |= {"HDG_DISK_PROGRAM": str(spy), "HDG_DISK_START": arguments[0] if arguments else "show"}
            command = ["quickshell", "--path", ROOT / "ui", "--no-duplicate"]
        with open(self.log, "ab") as log:
            self.window = subprocess.Popen(command, env=env, stdout=log, stderr=log)
        until(lambda: "hdg-disk" in self.tool("swaymsg", "-t", "get_tree"), what="fenêtre")
        if watched and scanned:
            self.wait("frame", lambda f: f["total"] and not f["progress"], what="premier scan")
        time.sleep(0.5)
        self.family()

    def state(self, topic):
        """Dernier état envoyé à la fenêtre pour ce sujet."""
        lines = self.trace.read_text().splitlines() if self.trace.exists() else []
        start = f'{{"topic":"{topic}"'
        for line in reversed(lines):
            if line.startswith(start):
                try:
                    return json.loads(line)["state"]
                except json.JSONDecodeError:
                    continue
        return None

    def wait(self, topic, check, what=None, within=10):
        def ready():
            state = self.state(topic)
            return state if state is not None and check(state) else None

        return until(ready, within, what or topic)

    def gone(self, topic):
        until(lambda: self.state(topic) is None, what=f"{topic} refermé")

    def view(self, name):
        self.wait("frame", lambda f: f["view"] == name, what=f"vue {name}")
        time.sleep(0.15)

    def row(self, name):
        return next(r for r in self.state("tree")["rows"] if r["name"] == name)

    def point(self, name):
        """Descend au clavier jusqu'à cet élément de l'arborescence."""
        names = [r["name"] for r in self.state("tree")["rows"]]
        self.keys("Home", *["Down"] * names.index(name))
        self.wait("pointed", lambda p: p and p["name"] == name, what=f"{name} désigné")

    def tool(self, *command, check=True):
        return subprocess.run(command, env=self.env, text=True, capture_output=True, timeout=10, check=check).stdout

    def run(self, program, *arguments):
        return subprocess.run([program, *arguments], env=self.env, text=True, capture_output=True, timeout=10)

    # --- Clavier et souris -------------------------------------------------------------------

    def keys(self, *keys):
        """Touches, au format de wtype. « ^ » combine Ctrl, « + » Maj."""
        arguments = ["-s", "100"]
        for key in keys:
            modifier = {"^": "ctrl", "+": "shift"}.get(key[0]) if len(key) > 1 else None
            name = key[1:] if modifier else key
            if key == "+Tab":
                name = "ISO_Left_Tab"  # Ce qu'un vrai clavier envoie.
            arguments += (["-M", modifier] if modifier else []) + ["-k", name]
            arguments += (["-m", modifier] if modifier else []) + ["-s", "70"]
        self.tool("wtype", *arguments)

    def type(self, text):
        self.tool("wtype", "-s", "100", "-d", "25", "--", text)

    def mouse(self, *actions):
        """Suite d'actions : (x, y) déplace, « press » et « release » cliquent, « right » clique à droite."""
        orders = {"press": "+", "release": "-", "right": "r"}
        for action in actions:
            self.pointer.stdin.write((orders.get(action) or "{} {}".format(*action)) + "\n")
            self.pointer.stdin.flush()
            time.sleep(0.06)

    def click(self, x, y):
        self.mouse((x, y), "press", "release")

    def click_right(self):
        self.mouse("right")

    def capture(self, name):
        time.sleep(0.4)
        CAPTURES.mkdir(parents=True, exist_ok=True)
        width, height = self.size
        self.tool("grim", "-g", f"0,0 {width}x{height}", str(CAPTURES / f"{name}.png"))

    def reach(self, top):
        """Abscisse du dernier point dessiné sous `top`, sans la barre de défilement."""
        time.sleep(0.4)
        width, height = self.size
        image = self.folder / "vue.ppm"
        self.tool("grim", "-t", "ppm", "-g", f"0,{top} {width - 14}x{height - top}", str(image))
        # En-tête PPM : format, dimensions, maximum, puis trois octets par point.
        pixels = image.read_bytes().split(b"\n", 3)[3]
        line = 3 * (width - 14)
        empty = pixels[-3:]
        for x in range(width - 15, -1, -1):
            if any(pixels[at:at + 3] != empty for at in range(3 * x, len(pixels), line)):
                return x
        return 0

    # --- Contrôles -----------------------------------------------------------------------------

    def family(self):
        """Processus de la fenêtre : Quickshell, le pont et leurs enfants.

        Le pont refuse que son environnement soit lu : il est reconnu à son parent, puis gardé en mémoire,
        pour être encore vu s'il lui survivait.
        """
        mine = f"XDG_RUNTIME_DIR={self.run_folder}".encode()
        running = {}
        for folder in Path("/proc").glob("[0-9]*"):
            try:
                name = (folder / "comm").read_text().strip()
                state, parent, *rest = (folder / "stat").read_text().rsplit(")", 1)[1].split()
            except OSError:
                continue
            if state != "Z":
                # Avec l'heure de départ, un numéro réutilisé n'est pas confondu.
                running[int(folder.name)] = (name, int(parent), rest[17])
        for pid in sorted(running):
            try:
                known = mine in Path(f"/proc/{pid}/environ").read_bytes()
            except OSError:
                known = False
            if known:
                self.seen.add((pid, running[pid][2]))
        ours = {pid for pid, start in self.seen if pid in running and running[pid][2] == start}
        while more := {pid for pid, (_, parent, _) in running.items() if parent in ours} - ours:
            ours |= more
        self.seen |= {(pid, running[pid][2]) for pid in ours}
        return [pid for pid in sorted(ours) if running[pid][0] in ("quickshell", "hdg-disk-gui", "hdg-disk")]

    def check(self):
        lines = self.log.read_text().splitlines()
        errors = "\n".join(line for line in lines if ERRORS.search(line))
        assert not errors, errors


@pytest.fixture(scope="session", autouse=True)
def programs():
    needed = ("sway", "swaymsg", "grim", "wtype", "quickshell", "dbus-daemon", "pkill")
    missing = [n for n in needed if not shutil.which(n)]
    assert not missing, f"programmes absents : {missing}"
    build_mouse()


@pytest.fixture
def desk(tmp_path, request):
    desk = Desk(tmp_path, getattr(request, "param", (1180, 760)))
    yield desk
    desk.close()
    if desk.log.exists():
        desk.check()
