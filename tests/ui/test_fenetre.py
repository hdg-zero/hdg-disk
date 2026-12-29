"""Vues, clavier, souris et fenêtre étroite."""

import os
import re
import signal
import time

import pytest
from conftest import MIB, ROOT, SCREEN, STRANGE, until, write

VIEWS = ["sources", "programs", "tree", "growth", "live", "volumes"]


def test_every_view_from_the_keyboard(desk):
    desk.open()
    for rank, view in enumerate(VIEWS, 1):
        desk.keys(str(rank))
        desk.view(view)
        desk.capture(view)
    # La même rangée de touches en AZERTY.
    for key, view in zip(["ampersand", "eacute", "quotedbl", "apostrophe", "parenleft", "minus"], VIEWS):
        desk.keys(key)
        desk.view(view)
    desk.keys("Escape")
    assert desk.window.wait(5) == 0
    until(lambda: desk.family() == [], what="aucun processus")


def test_sources(desk):
    desk.open()
    rows = desk.state("sources")["rows"]
    assert rows, "au moins target/ et le cache de pip"
    desk.keys("Down", "Return")
    opened = desk.wait("sources", lambda s: any(r["opened"] for r in s["rows"]), what="source dépliée")
    assert opened["count"] == len(rows)
    desk.capture("source-depliee")
    # Le filtre : Échap le quitte, il ne ferme pas la fenêtre.
    desk.keys("slash")
    desk.type("zzz")
    desk.wait("sources", lambda s: s["rows"] == [], what="filtre sans résultat")
    desk.capture("filtre")
    desk.keys("^a", "BackSpace", "Escape")
    desk.wait("sources", lambda s: len(s["rows"]) == len(rows), what="filtre retiré")
    assert desk.window.poll() is None


def test_tree_from_the_keyboard(desk):
    desk.open()
    desk.keys("3")
    desk.view("tree")
    desk.wait("tree", lambda t: t["count"] > 3)
    desk.point("Documents")
    desk.keys("Return")
    inside = desk.wait("tree", lambda t: t["crumbs"][-1][1] == "Documents", what="dossier ouvert")
    assert [r["name"] for r in inside["rows"]] == [STRANGE.replace("\n", "\ufffd"), "rapport.odt"]
    desk.capture("noms-sans-balisage")
    # Le marquage suit l'élément après un nouveau scan, et la vue reste dans le dossier.
    desk.keys("space")
    desk.wait("tree", lambda t: t["marked"] and t["marked"][0] == 1, what="élément marqué")
    scan = inside["scan"]
    desk.keys("F5")
    again = desk.wait("tree", lambda t: t["scan"] > scan, what="nouveau scan")
    assert again["crumbs"][-1][1] == "Documents" and again["marked"][0] == 1
    desk.keys("BackSpace")
    desk.wait("tree", lambda t: len(t["crumbs"]) == 1, what="retour au parent")
    desk.wait("pointed", lambda p: p and p["name"] == "Documents", what="dossier quitté désigné")


def test_treemap_with_the_mouse(desk):
    desk.open()
    desk.keys("3")
    desk.view("tree")
    tiles = desk.wait("map", lambda m: m["tiles"])["tiles"]
    # La carte occupe la moitié droite. Le plus grand rectangle, en haut à gauche, est Projets.
    node = desk.row("Projets")["node"]
    assert tiles[0][5] == node
    x, y = _corner(desk, tiles)
    desk.mouse((x + 40, y + 60))
    desk.wait("pointed", lambda p: p and p["name"] == "Projets" and p["folder"], what="survol")
    desk.capture("survol")
    desk.mouse("press", "release")
    desk.wait("tree", lambda t: t["crumbs"][-1][1] == "Projets", what="clic")
    desk.click_right()
    desk.wait("tree", lambda t: len(t["crumbs"]) == 1, what="clic droit")


def _corner(desk, tiles):
    """Origine de la carte, déduite de sa taille et de celle de la fenêtre."""
    right = max(t[0] + t[2] for t in tiles)
    bottom = max(t[1] + t[3] for t in tiles)
    margin = 24
    return desk.size[0] - margin - right, desk.size[1] - 12 - 18 - 8 - bottom


def test_programs_and_growth(desk):
    desk.open()
    desk.keys("2")
    desk.view("programs")
    first = desk.wait("programs", lambda p: p["rows"] and p["details"], what="premier programme choisi")["details"]
    desk.keys("Down")
    desk.wait("programs", lambda p: p["details"] != first, what="programme suivant")
    desk.keys("4")
    desk.view("growth")
    desk.keys("F5")
    desk.wait("growth", lambda g: len(g["scans"]) >= 2, what="deux scans comparables")
    desk.capture("croissance")


def test_folder_field(desk):
    desk.open()
    desk.keys("^l", "^a")
    desk.type(str(desk.home / "Images"))
    desk.keys("Return")
    desk.wait("frame", lambda f: f["folder"].endswith("/Images") and f["total"] and not f["progress"], what="dossier saisi")
    desk.keys("^l", "^a")
    desk.type("/inexistant")
    desk.keys("Return")
    desk.wait("frame", lambda f: f["error"], what="erreur affichée")
    desk.capture("erreur")


@pytest.mark.parametrize("desk", [(360, 640), (360, 400)], indirect=True, ids=["360x640", "360x400"])
def test_narrow_window(desk):
    desk.open()
    size = f"{desk.size[0]}x{desk.size[1]}"
    for rank, view in enumerate(VIEWS, 1):
        desk.keys(str(rank))
        desk.view(view)
        desk.capture(f"etroit-{size}-{view}")
    desk.keys("3")
    desk.view("tree")
    desk.keys("c")
    desk.wait("map", lambda m: m["tiles"] and max(t[0] + t[2] for t in m["tiles"]) < 360, what="carte étroite")
    desk.capture(f"etroit-{size}-carte")
    # Échap revient à la liste avant de fermer.
    desk.keys("Escape", "Delete")
    desk.wait("cleanup", lambda c: c["phase"] == "ready", what="confirmation")
    desk.capture(f"etroit-{size}-nettoyage")
    desk.keys("Escape", "j")
    desk.capture(f"etroit-{size}-journal")


@pytest.mark.parametrize("desk", [SCREEN], indirect=True, ids=["plein-ecran"])
def test_full_screen(desk):
    desk.open()
    # Croissance compare deux scans.
    desk.keys("4", "F5")
    desk.wait("growth", lambda g: len(g["scans"]) >= 2, what="deux scans comparables")
    for rank, view in enumerate(VIEWS, 1):
        desk.keys(str(rank))
        desk.view(view)
        desk.capture(f"large-{view}")
        # Sous la barre du dossier, chaque vue va jusqu'à la marge de droite.
        assert desk.reach(top=70) > desk.size[0] - 50, view


def test_text_is_never_markup():
    """Un seul composant affiche du texte, et il refuse le balisage."""
    text = (ROOT / "ui/components/UiText.qml").read_text()
    assert "textFormat: Text.PlainText" in text
    for file in (ROOT / "ui").rglob("*.qml"):
        source = file.read_text()
        assert not re.search(r"RichText|StyledText|AutoText|MarkdownText", source), file
        for block in re.findall(r"\bText \{[^}]*", source):
            assert "PlainText" in block, f"{file} : {block}"


# Barre du haut, dans une fenêtre large.
HOME, SYSTEM, SCAN = (658, 36), (692, 36), (762, 36)


def test_scan_can_be_stopped_or_replaced(desk):
    desk.open()
    before = desk.state("sources")
    during_a_scan(desk, SCAN)
    stopped = desk.wait("frame", lambda f: not f["progress"], what="scan arrêté")
    assert stopped["total"] and desk.state("sources")["rows"] == before["rows"], "les résultats précédents restent"
    # Un autre dossier pendant un scan : le premier est abandonné, le second aboutit.
    during_a_scan(desk, HOME)
    done = desk.wait("frame", lambda f: not f["progress"], what="scan remplacé")
    assert done["folder"] == str(desk.home) and not done["error"]


def during_a_scan(desk, button):
    """Clique pendant un scan du système. Le pont est suspendu entre-temps : ce scan peut être très court."""
    bridge = next(pid for pid in desk.family() if b"--bridge" in open(f"/proc/{pid}/cmdline", "rb").read())
    desk.click(*SYSTEM)
    desk.wait("frame", lambda f: f["progress"], what="scan du système")
    os.kill(bridge, signal.SIGSTOP)
    time.sleep(0.2)
    desk.click(*button)
    time.sleep(0.2)
    os.kill(bridge, signal.SIGCONT)


def test_layers_and_alias(desk):
    write(desk.home / ".config/mystere/donnees", 9 * MIB)
    desk.open()
    desk.keys("2")
    shown = desk.wait("programs", lambda p: p["rows"])
    everything = shown["count"]
    # Maj+Tab revient au filtre ; les pastilles le suivent, « Tous » d'abord.
    desk.keys("+Tab", "Tab", "Tab", "Return")
    layer = desk.wait("programs", lambda p: p["layer"], what="couche filtrée")
    assert 0 < layer["count"] < everything
    # La pastille garde le clavier : Entrée la retire.
    desk.keys("Return")
    desk.wait("programs", lambda p: p["layer"] is None, what="toutes les couches")
    # Le filtre garde le clavier pendant que la liste change sous lui.
    desk.keys("slash")
    desk.type("hdg")
    found = desk.wait("programs", lambda p: p["filter"] == "hdg", what="filtre")
    assert [r["name"] for r in found["rows"]] == ["hdg-disk"]
    desk.keys("Return")
    desk.wait("programs", lambda p: p["details"] and p["details"]["correctable"], what="programme corrigeable")
    # Entrée passe d'un champ au suivant, puis enregistre.
    desk.click(960, 323)
    desk.type(".config/mystere")
    desk.keys("Return")
    desk.type("Mystère")
    desk.keys("Return")
    desk.wait("programs", lambda p: p["details"] and p["details"]["status"], what="correction enregistrée")
    desk.capture("alias")
    assert "Mystère" in (desk.home / ".config/hdg-disk/aliases.toml").read_text()


def test_compare_other_scans(desk):
    desk.open()
    for _ in range(2):
        scan = desk.state("sources")["scan"]
        desk.keys("F5")
        desk.wait("sources", lambda s: s["scan"] > scan, what="nouveau scan")
    desk.keys("4")
    first = desk.wait("growth", lambda g: len(g["scans"]) == 3, what="trois scans")
    desk.keys("Tab", "Return")
    desk.capture("choix-du-scan")
    desk.keys("Down", "Return")
    desk.wait("growth", lambda g: g["old"] != first["old"], what="autre comparaison")
    desk.capture("autre-comparaison")
