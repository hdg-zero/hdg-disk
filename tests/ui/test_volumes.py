"""Volumes et phrase secrète, avec les disques simulés de `scripts/demo-volumes.sh`."""

import re
import time

from conftest import until

SECRET = "Xq7#vK2p!Zr9mTw4"
LOCKED = "/dev/sdb2"


def volumes(desk):
    state = desk.state("volumes")
    return [v for d in state["drives"] for v in d["volumes"]] + state["others"]


def actions(volume):
    return [name for name, _ in volume["actions"]]


def test_disks_are_shown_and_the_system_is_protected(desk):
    desk.open()
    assert desk.state("volumes") is None, "aucun relevé avant la première visite"
    desk.keys("6")
    desk.view("volumes")
    desk.wait("volumes", lambda v: len(v["drives"]) == 3, what="trois disques")
    critical = [v for v in volumes(desk) if v["critical"]]
    assert critical and all(not {"unmount", "lock"} & set(actions(v)) for v in critical)
    desk.capture("volumes")


def test_unlock_from_the_command_line(desk):
    # Le lancement de l'agent, tel quel.
    unlock = "unlock:" + LOCKED.encode().hex()
    desk.open(unlock, scanned=False)
    desk.view("volumes")
    desk.wait("volumes", lambda v: v["prompt"], what="saisie ouverte")
    assert desk.state("frame")["total"] is None and desk.state("frame")["progress"] is None, "aucun scan"
    desk.type("ouvre")
    desk.keys("x", "BackSpace")
    desk.type("-toi")
    desk.wait("volumes", lambda v: v["prompt"]["length"] == 9, what="neuf caractères")
    desk.capture("phrase-secrete")
    desk.keys("Return")
    done = desk.wait("volumes", lambda v: v["outcome"], what="volume ouvert")
    assert done["outcome"][1] and done["prompt"] is None, done["outcome"]
    desk.capture("deverrouille")


def test_the_secret_stays_out_of_logs_arguments_and_memory(desk):
    desk.env["RUST_LOG"] = "trace"
    desk.open("--unlock", LOCKED, watched=False)
    time.sleep(1.5)
    seen = []
    desk.type(SECRET[:8])
    seen += _arguments(desk)
    desk.type(SECRET[8:])
    desk.keys("Return")
    # Le refus d'une mauvaise phrase, pour lire aussi le message d'erreur.
    for _ in range(20):
        seen += _arguments(desk)
        time.sleep(0.05)
    desk.capture("phrase-refusee")
    assert not [line for line in seen if SECRET[:4] in line or SECRET[-4:] in line]
    log = desk.log.read_text()
    assert SECRET[:4] not in log and SECRET[-4:] not in log
    assert not _copies(desk), "la phrase reste lisible en mémoire"


def _arguments(desk):
    lines = []
    for pid in desk.family():
        for name in ("cmdline", "environ"):
            try:
                lines.append(open(f"/proc/{pid}/{name}", "rb").read().decode(errors="replace"))
            except OSError:
                continue
    return lines


def _copies(desk):
    """Morceaux de six caractères de la phrase, en UTF-8 ou en UTF-16, dans les processus de la fenêtre."""
    parts = [SECRET[i : i + 6] for i in range(len(SECRET) - 5)]
    wanted = [part.encode(kind) for part in parts for kind in ("utf-8", "utf-16-le")]
    found, witnesses = [], 0
    processes = desk.family()
    for pid in processes:
        try:
            memory = open(f"/proc/{pid}/mem", "rb", 0)
        except PermissionError:
            continue  # Le pont refuse d'être lu, même par son utilisateur.
        with memory, open(f"/proc/{pid}/maps") as regions:
            for region in regions:
                low, high, access = re.match(r"(\w+)-(\w+) (\S+)", region).groups()
                if not access.startswith("rw"):
                    continue
                try:
                    memory.seek(int(low, 16))
                    content = memory.read(int(high, 16) - int(low, 16))
                except (OSError, ValueError, OverflowError):
                    continue
                found += [(pid, part) for part in wanted if part in content]
                witnesses += "Phrase secrète".encode("utf-16-le") in content
    assert witnesses, "la mémoire de la fenêtre n'a pas été lue"
    return found


def test_eject_and_plug(desk):
    desk.open()
    desk.keys("6")
    desk.wait("volumes", lambda v: len(v["drives"]) == 3, what="trois disques")
    address = desk.env["DBUS_SYSTEM_BUS_ADDRESS"]
    desk.tool("dbus-send", f"--bus={address}", "--print-reply", "--dest=org.freedesktop.UDisks2", "/demo",
              "io.github.hdg_zero.Disk.Demo.Plug")
    desk.wait("volumes", lambda v: len(v["drives"]) == 4, what="clé branchée")
    desk.capture("cle-branchee")


def test_missing_udisks(desk):
    desk.env["DBUS_SYSTEM_BUS_ADDRESS"] = "unix:path=/nonexistent"
    desk.open()
    desk.keys("6")
    desk.wait("volumes", lambda v: v["error"], what="erreur affichée")
    desk.capture("sans-udisks")


def test_mount_unmount_and_eject(desk):
    desk.open()
    desk.keys("6")
    desk.wait("volumes", lambda v: len(v["drives"]) == 3, what="trois disques")

    def offers(label):
        return lambda _: any(v["name"] == "PHOTOS" and label in [name for _, name in v["actions"]] for v in volumes(desk))

    # Entrée déclenche la première action de la ligne ; Tab atteint les suivantes.
    order = [v["name"] for v in volumes(desk)]
    desk.keys(*["Down"] * (order.index("PHOTOS") + 1), "Return")
    desk.wait("volumes", offers("Démonter"), what="volume monté")
    desk.capture("monte")
    desk.keys("Tab", "Tab", "Return")
    desk.wait("volumes", offers("Monter"), what="volume démonté")
    # « Éjecter » précède la première ligne du disque.
    desk.wait("volumes", lambda v: not v["running"], what="opération finie")
    desk.keys("+Tab", "Return")
    done = desk.wait("volumes", lambda v: len(v["drives"]) == 2 or "éject" in str(v["outcome"]).lower(), what="disque éjecté")
    assert done["outcome"][1], done["outcome"]
    desk.capture("ejecte")
