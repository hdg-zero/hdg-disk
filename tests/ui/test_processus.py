"""Lancements, unicité, repos et relevés « En direct »."""

import os
import time

from conftest import CLI, GUI, until


def test_cli_opens_a_single_window(desk):
    desk.open("ui", program=CLI, watched=False)
    assert '"app_id": "hdg-disk"' in desk.tool("swaymsg", "-t", "get_tree")
    before = sorted(desk.family())
    assert len(before) == 2, "Quickshell et le pont"
    # Les trois lancements s'adressent à la fenêtre ouverte.
    for command in ([CLI, "ui"], [GUI, desk.home / "Images"], [GUI, "--unlock", "/dev/sdb2"]):
        assert desk.run(*command).returncode == 0
    time.sleep(0.6)
    assert sorted(desk.family()) == before
    desk.capture("seconde-ouverture")
    assert desk.run(CLI, "ui", "--toggle").returncode == 0
    assert desk.window.wait(5) == 0
    until(lambda: desk.family() == [], what="aucun processus")
    desk.open("ui", "--toggle", program=CLI, watched=False)
    assert len(desk.family()) == 2


def test_command_line(desk):
    assert "Usage" in desk.run(GUI, "--help").stdout
    assert desk.run(GUI, "--version").stdout.startswith("hdg-disk-gui ")
    for arguments in (["--inconnu"], ["--unlock"]):
        assert desk.run(GUI, *arguments).returncode == 2
    # La ligne de commande marche sans Quickshell, et l'absence de la fenêtre s'explique.
    desk.env["PATH"] = str(desk.folder)
    assert desk.run(CLI, "scan", desk.home).returncode == 0
    refused = desk.run(CLI, "ui")
    assert refused.returncode == 1 and "quickshell est introuvable" in refused.stderr


def test_live_readings_stop_when_hidden(desk):
    desk.open()

    def readings(seconds=3.2):
        start = desk.trace.stat().st_size
        time.sleep(seconds)
        with open(desk.trace, "rb") as trace:
            trace.seek(start)
            return sum(line.startswith(b'{"topic":"live"') for line in trace)

    assert readings() == 0, "aucun relevé sur une autre vue"
    desk.keys("5")
    desk.view("live")
    desk.wait("live", lambda s: True)
    desk.capture("en-direct")
    # Le fichier écrit garantit des débits différents d'un relevé à l'autre.
    noise = desk.start("bruit", ["sh", "-c", 'while :; do head -c 300000 /dev/urandom > "$HOME/bruit"; sleep .2; done'])
    assert readings(4) >= 1
    desk.tool("swaymsg", "workspace", "2")
    time.sleep(3.6)
    assert readings() == 0, "aucun relevé sur un autre bureau"
    desk.tool("swaymsg", "workspace", "1")
    until(lambda: readings(1.6) >= 1, what="relevés au retour")
    desk.keys("1")
    time.sleep(0.3)
    assert readings() == 0
    noise.kill()


def test_idle(desk):
    """Aucun travail au repos : ni minuterie, ni relevé, ni image."""
    desk.open(watched=False)
    time.sleep(3)
    tick = 1000 / os.sysconf("SC_CLK_TCK")
    for key in ("1", "3", "6"):
        desk.keys(key)
        time.sleep(1.5)
        before = _cpu(desk)
        time.sleep(3)
        assert (_cpu(desk) - before) * tick <= 10, f"vue {key}"


def _cpu(desk):
    fields = [open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split() for pid in desk.family()]
    return sum(int(f[11]) + int(f[12]) for f in fields)
