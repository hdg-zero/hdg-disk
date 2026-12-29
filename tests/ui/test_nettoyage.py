"""Nettoyage : rien ne part sans confirmation, et rien ne se perd en chemin."""

import json

from conftest import MIB, write


def tree(desk):
    desk.open()
    desk.keys("3")
    desk.view("tree")
    desk.wait("tree", lambda t: t["count"] > 3)


def ready(desk):
    return desk.wait("cleanup", lambda c: c["phase"] == "ready", what="simulation prête")


def test_nothing_happens_without_confirmation(desk):
    tree(desk)
    photo = desk.home / "Images/photo.jpg"
    desk.point("Images")
    desk.keys("Delete")
    plan = ready(desk)
    assert plan["runnable"] and plan["permanent"] is False and plan["commands"]
    desk.capture("nettoyage")
    # Le bouton « Annuler » a le clavier : Entrée ne supprime rien. Les raccourcis des vues se taisent.
    desk.keys("1", "F5", "Return")
    desk.gone("cleanup")
    assert photo.exists() and desk.state("frame")["view"] == "tree"
    desk.keys("Delete")
    ready(desk)
    desk.keys("Escape")
    desk.gone("cleanup")
    assert photo.exists()
    assert not (desk.home / ".local/share/Trash").exists()
    assert not (desk.home / ".local/state/hdg-disk/actions.log").exists()


def test_trash_then_journal(desk):
    tree(desk)
    desk.point("Images")
    desk.keys("space", "Delete")
    ready(desk)
    desk.keys("Right", "Return")
    # L'arbre reste celui du scan ; le bandeau propose d'en refaire un.
    assert "corbeille" in desk.wait("frame", lambda f: f["cleaned"], what="résultat affiché")["cleaned"]
    desk.gone("cleanup")
    assert not (desk.home / "Images").exists()
    assert (desk.home / ".local/share/Trash/files/Images/photo.jpg").exists()
    assert desk.state("tree")["marked"] is None
    lines = (desk.home / ".local/state/hdg-disk/actions.log").read_text().splitlines()
    assert len(lines) == 1 and json.loads(lines[0])["success"]
    desk.capture("nettoye")
    desk.keys("j")
    assert len(desk.wait("log", lambda l: l, what="journal")) == 1
    desk.capture("journal")


def test_permanent_deletion_is_simulated_again(desk):
    tree(desk)
    desk.point("Images")
    desk.keys("Delete")
    first = ready(desk)
    # L'option se trouve avant les boutons ; « Annuler » a le clavier à l'ouverture.
    desk.keys("+Tab", "space")
    second = desk.wait("cleanup", lambda c: c["permanent"] and c["phase"] == "ready", what="nouvelle simulation")
    assert second["plan"] != first["plan"] and second["commands"] != first["commands"]
    desk.capture("definitif")
    assert (desk.home / "Images").exists()
    desk.keys("Tab", "Right", "Return")
    desk.wait("frame", lambda f: f["cleaned"], what="résultat affiché")
    assert not (desk.home / "Images").exists()
    assert not (desk.home / ".local/share/Trash").exists()


def test_protected_folder_is_refused(desk):
    tree(desk)
    desk.point(".ssh")
    desk.keys("Delete")
    plan = ready(desk)
    assert plan["refused"] and not plan["runnable"]
    desk.capture("refus")
    # Le bouton est inerte, au clavier aussi.
    desk.keys("Right", "Return", "Tab", "Return")
    assert (desk.home / ".ssh/id_ed25519").exists()


def test_a_started_deletion_ends_before_the_window(desk):
    many = desk.home / "Milliers"
    for index in range(30_000):
        if index % 1000 == 0:
            (many / str(index // 1000)).mkdir(parents=True)
        (many / str(index // 1000) / str(index)).touch()
    write(many / "gros", 80 * MIB)
    tree(desk)
    desk.point("Milliers")
    desk.keys("Delete")
    ready(desk)
    desk.keys("+Tab", "space")
    desk.wait("cleanup", lambda c: c["permanent"] and c["phase"] == "ready", what="nouvelle simulation")
    desk.tool("wtype", "-k", "Tab", "-s", "60", "-k", "Right", "-s", "60", "-k", "Return", "-M", "ctrl", "-k", "w")
    assert desk.window.wait(20) == 0
    assert not many.exists()
    assert (desk.home / ".local/state/hdg-disk/actions.log").exists()
