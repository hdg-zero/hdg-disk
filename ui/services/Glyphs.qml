pragma Singleton
import QtQuick

// Pictogrammes Material Design de la Nerd Font, par nom.
QtObject {
    readonly property string search: "\u{F0349}"
    readonly property string back: "\u{F0141}"
    readonly property string next: "\u{F0142}"
    readonly property string expand: "\u{F0140}"
    readonly property string up: "\u{F005D}"
    readonly property string check: "\u{F012C}"
    readonly property string close: "\u{F0156}"
    readonly property string copy: "\u{F018F}"
    readonly property string warning: "\u{F002A}"
    readonly property string scan: "\u{F0450}"
    readonly property string stop: "\u{F04DB}"
    readonly property string clean: "\u{F00E2}"
    readonly property string trash: "\u{F0A7A}"
    readonly property string home: "\u{F02DC}"
    readonly property string system: "\u{F048B}"
    readonly property string journal: "\u{F02DA}"
    readonly property string map: "\u{F0574}"
    readonly property string list: "\u{F0279}"
    readonly property string marked: "\u{F0132}"
    readonly property string unmarked: "\u{F0131}"
    readonly property string eject: "\u{F01EA}"
    readonly property string health: "\u{F05F6}"

    readonly property var views: ({
        sources: "\u{F0328}",
        programs: "\u{F03D6}",
        tree: "\u{F0645}",
        growth: "\u{F012A}",
        live: "\u{F0430}",
        volumes: "\u{F02CA}"
    })
    readonly property var kinds: ({
        folder: "\u{F024B}",
        file: "\u{F0214}",
        link: "\u{F0339}"
    })
    readonly property var volumes: ({
        drive: "\u{F02CA}",
        lock: "\u{F033E}",
        unlock: "\u{F0FC6}"
    })
}
