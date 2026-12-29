pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Lien avec `hdg-disk-gui --bridge`, lancé et arrêté avec la fenêtre. Il envoie par sujets l'état de ce
// qui est affiché ; l'interface le montre et renvoie des demandes, sans rien décider elle-même.
Singleton {
    id: root

    readonly property var idle: ({
        version: "", view: "sources", folder: "", progress: null, total: null,
        counts: { sources: null, programs: null, volumes: null },
        error: null, cleaned: null, helper: false, busy: false
    })

    // Un sujet par propriété, sous le nom que lui donne le pont.
    property var frame: idle
    property var cleanup: null
    property var log: null
    property var sources: null
    property var programs: null
    property var tree: null
    property var map: null
    property var pointed: null
    property var growth: null
    property var live: null
    property var volumes: null

    property bool ready: false

    function request(method, params) {
        if (process.running) {
            process.write(JSON.stringify(Object.assign({ method: method }, params)) + "\n");
        }
    }

    // Une frappe de la phrase secrète. Elle n'est gardée nulle part ici.
    function type(text) {
        process.write(JSON.stringify({ secret: text }) + "\n");
    }

    function read(line) {
        const news = JSON.parse(line);
        root[news.topic] = news.state;
        ready = true;
    }

    Process {
        id: process
        running: true
        stdinEnabled: true
        command: [Quickshell.env("HDG_DISK_PROGRAM") || "hdg-disk-gui", "--bridge",
            Quickshell.env("HDG_DISK_START") || "show"]
        stdout: SplitParser { onRead: line => root.read(line) }
        onExited: {
            root.ready = false;
            root.cleanup = null;
            root.frame = root.idle;
            retry.start();
        }
    }

    Timer {
        id: retry
        interval: 1000
        onTriggered: process.running = true
    }
}
