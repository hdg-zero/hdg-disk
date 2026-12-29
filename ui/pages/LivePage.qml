pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Débits, fichiers écrits et fichiers fantômes. Rien n'est relevé quand cette page n'est pas affichée.
FocusScope {
    id: root

    readonly property var view: Bridge.live
    readonly property var events: view?.events ?? null

    readonly property bool compact: width < 420

    function edit() {}

    function back() {
        return false;
    }

    ScrollColumn {
        focus: true
        anchors.fill: parent
        scrolls: true

        PageTitle { title: qsTr("En direct") }
        Facts { facts: root.view?.facts ?? [] }
        GridLayout {
            Layout.fillWidth: true
            columns: width > 760 ? 2 : 1
            uniformCellWidths: true
            columnSpacing: Theme.spacingXl
            rowSpacing: Theme.spacingXl

            Table {
                title: qsTr("Applications")
                empty: qsTr("Aucune mesure disponible.")
                columns: [qsTr("Nom"), qsTr("Écriture"), qsTr("Lecture")]
                widths: root.compact ? [0, 66, 66] : [0, 84, 84]
                rows: (root.view?.groups ?? []).map(([name, group, write, read]) => ({
                    tip: group,
                    cells: [name, write[0], read[0]],
                    tones: ["primary", write[1] ? "primary" : "muted", read[1] ? "primary" : "muted"]
                }))
            }
            Table {
                title: qsTr("Processus")
                empty: qsTr("Aucune écriture détectée.")
                columns: [qsTr("Nom"), qsTr("PID"), qsTr("Écriture"), qsTr("Cumul")]
                widths: root.compact ? [0, 48, 60, 62] : [0, 58, 84, 70]
                rows: (root.view?.processes ?? []).map(([name, pid, write, total]) => ({
                    tip: "",
                    cells: [name, pid, write[0], total],
                    tones: ["primary", "muted", write[1] ? "primary" : "muted", "secondary"]
                }))
            }
            Section {
                Layout.alignment: Qt.AlignTop
                title: qsTr("Fichiers écrits")

                UiText {
                    visible: root.events !== null && !root.events.enabled
                    Layout.fillWidth: true
                    muted: true
                    wrapMode: Text.Wrap
                    text: qsTr("Avec fanotify, chaque fichier écrit s'affiche ici avec le programme qui l'écrit. La surveillance est inactive. Pour l'activer :")
                }
                CopyRow {
                    visible: root.events !== null && !root.events.enabled
                    Layout.leftMargin: -Theme.spacingSm
                    text: root.events?.command ?? ""
                    wrapped: true
                }
                UiText {
                    visible: text !== ""
                    Layout.fillWidth: true
                    text: root.events?.error ?? ""
                    color: Theme.warning
                    wrapMode: Text.Wrap
                }
                RowLayout {
                    visible: root.events?.enabled ?? false
                    spacing: Theme.spacingSm

                    Dot {
                        visible: root.events?.shown ?? false
                        color: Theme.success
                    }
                    UiText {
                        visible: root.events?.shown ?? false
                        Layout.fillWidth: true
                        text: root.events?.summary ?? ""
                        muted: true
                        font.pixelSize: Theme.fontSizeSmall
                    }
                    ActionButton {
                        quiet: root.events?.shown ?? false
                        text: root.events?.shown ? qsTr("Arrêter") : qsTr("Afficher le flux")
                        onClicked: Bridge.request("events", { on: !root.events.shown })
                    }
                }
                Rows {
                    widths: [130, 0]
                    leading: 2
                    rows: (root.events?.rows ?? []).map(([program, detail, path]) => ({
                        tip: detail + "\n" + path, cells: [program, path], tones: ["primary", "secondary"]
                    }))
                }
            }
            Table {
                title: qsTr("Fichiers supprimés encore ouverts")
                empty: qsTr("Aucun processus ne retient l'espace d'un fichier supprimé.")
                columns: [qsTr("Fichier"), qsTr("Processus"), qsTr("PID"), qsTr("Taille")]
                widths: root.compact ? [0, 70, 48, 62] : [0, 90, 58, 70]
                rows: (root.view?.ghosts ?? []).map(([program, pid, path, size]) => ({
                    tip: qsTr("%1\nRedémarrer ce processus libère l'espace.").arg(path),
                    cells: [path, program, pid, size],
                    tones: ["secondary", "primary", "muted", "warning"]
                }))
            }
        }
    }

    component Table: Section {
        id: table

        property string empty: ""
        property var columns: []
        property var widths: []
        property var rows: []

        Layout.alignment: Qt.AlignTop

        UiText {
            visible: root.view !== null && table.rows.length === 0
            Layout.fillWidth: true
            text: table.empty
            muted: true
            wrapMode: Text.Wrap
        }
        Rows {
            widths: table.widths
            rows: table.rows.length === 0 ? [] : [{
                tip: "", cells: table.columns, tones: table.columns.map(() => "muted")
            }, ...table.rows]
        }
    }

    // Lignes d'un tableau. Une largeur nulle prend la place restante ; après les `leading` premières, les
    // colonnes sont alignées à droite.
    component Rows: ColumnLayout {
        id: table

        property var widths: []
        property var rows: []
        property int leading: 1

        Layout.fillWidth: true
        spacing: 0

        Repeater {
            model: table.rows.length

            RowLayout {
                id: row
                required property int index
                readonly property var value: table.rows[index] ?? { tip: "", cells: [], tones: [] }

                Layout.fillWidth: true
                spacing: Theme.spacingSm

                HoverHandler { id: pointer }
                Tip {
                    visible: pointer.hovered && text !== ""
                    text: row.value.tip
                }

                Repeater {
                    model: table.widths.length

                    UiText {
                        required property int index
                        readonly property int wanted: table.widths[index]

                        Layout.fillWidth: wanted === 0
                        Layout.preferredWidth: wanted === 0 ? 1 : wanted
                        Layout.preferredHeight: 26
                        verticalAlignment: Text.AlignVCenter
                        horizontalAlignment: index < table.leading ? Text.AlignLeft : Text.AlignRight
                        text: row.value.cells[index] ?? ""
                        color: Theme.tone(row.value.tones[index])
                        elide: wanted === 0 ? Text.ElideMiddle : Text.ElideRight
                        font.features: ({ tnum: 1 })
                    }
                }
            }
        }
    }
}
