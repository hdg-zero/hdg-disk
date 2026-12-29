pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Un disque : sa santé, puis ses volumes.
ColumnLayout {
    id: root

    property var drive: ({ id: "", name: "", detail: "", ejectable: false, smart: false, health: null, volumes: [] })
    property bool busy: false
    property var prompt: null
    readonly property var health: drive.health
    readonly property bool compact: width < 520
    readonly property var blank: ({
        id: "", depth: 0, name: "", detail: "", icon: "drive", tone: "", size: "", usage: null, status: "",
        critical: false, actions: []
    })

    // La saisie d'une phrase secrète est terminée.
    signal typed()

    Layout.fillWidth: true
    spacing: Theme.spacingSm

    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.spacingXs

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            UiText {
                Layout.fillWidth: true
                text: root.drive.name
                font.pixelSize: Theme.fontSizeHeading
                font.weight: Font.Medium
                Accessible.role: Accessible.Heading
            }
            UiText {
                visible: text !== ""
                Layout.fillWidth: true
                text: root.drive.detail
                muted: true
                font.pixelSize: Theme.fontSizeSmall
            }
        }
        IconButton {
            visible: root.drive.smart
            enabled: !root.busy
            glyph: Glyphs.health
            text: qsTr("Relire la santé, quitte à réveiller le disque")
            onClicked: Bridge.request("drive", { id: root.drive.id, action: "refresh-health" })
        }
        ActionButton {
            visible: root.drive.ejectable
            enabled: !root.busy
            glyph: Glyphs.eject
            text: root.compact ? "" : qsTr("Éjecter")
            Accessible.name: qsTr("Éjecter")
            onClicked: Bridge.request("drive", { id: root.drive.id, action: "eject" })
        }
    }
    Facts {
        visible: root.health !== null
        size: Theme.fontSizeBody
        facts: root.health === null ? []
            : [{ label: qsTr("Santé"), value: root.health.label, tone: root.health.tone }, ...root.health.facts]
    }
    Repeater {
        model: root.health?.warnings ?? []

        UiText {
            required property string modelData

            Layout.fillWidth: true
            text: modelData
            color: Theme.tone(root.health?.tone)
            wrapMode: Text.Wrap
        }
    }
    Repeater {
        model: root.drive.volumes.length

        ColumnLayout {
            id: entry
            required property int index
            readonly property var volume: root.drive.volumes[index] ?? root.blank
            readonly property bool asked: root.prompt !== null && root.prompt.volume === volume.id

            Layout.fillWidth: true
            spacing: 0

            VolumeRow {
                volume: entry.volume
                busy: root.busy
            }
            Loader {
                id: prompt
                active: entry.asked
                visible: active
                Layout.fillWidth: true
                Layout.leftMargin: root.compact ? 0 : 34
                sourceComponent: SecretInput { length: root.prompt?.length ?? 0 }
                // Après la page, qui prend le clavier quand elle vient d'être construite.
                onLoaded: Qt.callLater(() => prompt.item?.forceActiveFocus(Qt.TabFocusReason))
                onActiveChanged: if (!active) root.typed()
            }
        }
    }
}
