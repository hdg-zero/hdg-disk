pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Dossier à analyser, avancement du scan et taille totale.
ColumnLayout {
    id: root

    readonly property bool compact: width < 620
    readonly property bool scanning: Bridge.frame.progress !== null

    signal finished()

    function edit() {
        field.forceActiveFocus(Qt.ShortcutFocusReason);
        field.selectAll();
    }

    function scan() {
        Bridge.request("scan", { path: field.text });
        finished();
    }

    spacing: 6

    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.spacingXs

        InputField {
            id: field
            Layout.maximumWidth: root.compact ? Number.POSITIVE_INFINITY : Math.max(420, root.width * 0.45)
            placeholderText: qsTr("Dossier à analyser")
            Keys.onReturnPressed: root.scan()
            Keys.onEnterPressed: root.scan()
            Keys.onEscapePressed: {
                text = Bridge.frame.folder;
                root.finished();
            }

            Connections {
                target: Bridge
                function onFrameChanged() {
                    // La saisie en cours passe avant ce que dit le pont.
                    if (!field.activeFocus) {
                        field.text = Bridge.frame.folder;
                    }
                }
            }
        }
        IconButton {
            glyph: Glyphs.home
            text: qsTr("Dossier personnel")
            onClicked: Bridge.request("scan-place", { place: "home" })
        }
        IconButton {
            glyph: Glyphs.system
            text: qsTr("Système entier")
            onClicked: Bridge.request("scan-place", { place: "system" })
        }
        ActionButton {
            readonly property string title: root.scanning ? qsTr("Arrêter") : qsTr("Scanner")

            primary: !root.scanning
            glyph: root.scanning ? Glyphs.stop : Glyphs.scan
            text: root.compact ? "" : title
            Accessible.name: title
            onClicked: root.scanning ? Bridge.request("stop-scan") : root.scan()
        }
        Item { Layout.fillWidth: !root.compact }
        Status { visible: !root.compact }
    }
    Status { visible: root.compact && text !== "" }

    component Status: RowLayout {
        readonly property string text: Bridge.frame.progress ?? Bridge.frame.total ?? ""

        spacing: 6

        Spinner {
            visible: root.scanning && parent.visible
            size: 13
        }
        UiText {
            text: parent.text
            muted: true
            font.features: ({ tnum: 1 })
        }
    }
}
