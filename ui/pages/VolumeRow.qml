pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Un volume et ses actions. Entrée déclenche la première.
Control {
    id: root

    property var volume: ({})
    property bool busy: false
    readonly property bool compact: width < 640
    // Étroite, tout s'aligne sous le nom.
    readonly property int inset: compact ? 30 : 0
    readonly property bool navigable: true

    function act(action) {
        if (!busy) {
            Bridge.request("volume", { id: volume.id, action: action });
        }
    }

    Layout.fillWidth: true
    Layout.leftMargin: -Theme.spacingSm + Theme.spacingLg * volume.depth
    Layout.rightMargin: -Theme.spacingSm
    padding: Theme.spacingSm
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.name: volume.name + ", " + volume.status
    Keys.onReturnPressed: event => {
        event.accepted = activeFocus && volume.actions.length > 0;
        if (event.accepted) {
            act(volume.actions[0][0]);
        }
    }

    background: Rectangle {
        radius: Theme.radius
        color: root.hovered ? Theme.surface : "transparent"

        FocusRing { visible: root.visualFocus }
    }
    contentItem: GridLayout {
        columns: root.compact ? 1 : 4
        columnSpacing: Theme.spacingMd
        rowSpacing: 6

        RowLayout {
            Layout.fillWidth: true
            Layout.preferredWidth: 170
            spacing: 10

            Glyph {
                size: 16
                text: Glyphs.volumes[root.volume.icon] ?? ""
                color: Theme.tone(root.volume.tone)
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                UiText {
                    Layout.fillWidth: true
                    text: root.volume.name
                    font.pixelSize: Theme.fontSizeName
                }
                UiText {
                    Layout.fillWidth: true
                    text: root.volume.detail
                    muted: true
                    font.pixelSize: Theme.fontSizeSmall
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: root.compact
            Layout.leftMargin: root.inset
            Layout.preferredWidth: 160
            Layout.maximumWidth: root.compact ? Number.POSITIVE_INFINITY : 160
            spacing: 5

            UiText {
                Layout.fillWidth: true
                text: root.volume.usage?.text ?? root.volume.size
                secondary: true
                font.pixelSize: Theme.fontSizeSmall
                font.features: ({ tnum: 1 })
            }
            Gauge {
                visible: root.volume.usage !== null
                Layout.fillWidth: true
                ratio: root.volume.usage?.ratio ?? 0
                tint: Theme.tone(root.volume.usage?.tone)
            }
        }
        UiText {
            visible: text !== ""
            Layout.fillWidth: true
            Layout.leftMargin: root.inset
            Layout.preferredWidth: 110
            text: root.volume.status
            secondary: true
            font.pixelSize: Theme.fontSizeSmall
            elide: Text.ElideMiddle

            HoverHandler { id: pointer }
            Tip {
                visible: pointer.hovered && parent.truncated
                text: root.volume.status
            }
        }
        Row {
            visible: root.volume.critical || root.volume.actions.length > 0 || !root.compact
            Layout.leftMargin: root.inset
            Layout.alignment: root.compact ? Qt.AlignLeft : Qt.AlignRight
            Layout.preferredWidth: root.compact ? -1 : 190
            layoutDirection: root.compact ? Qt.LeftToRight : Qt.RightToLeft
            spacing: 2

            UiText {
                visible: root.volume.critical
                height: 30
                leftPadding: root.compact ? 0 : 13
                rightPadding: 13
                verticalAlignment: Text.AlignVCenter
                text: qsTr("Système")
                muted: true
                font.pixelSize: Theme.fontSizeSmall

                HoverHandler { id: reason }
                Tip {
                    visible: reason.hovered
                    text: qsTr("Nécessaire au système : ne peut pas être démonté ici")
                }
            }
            Repeater {
                model: root.volume.actions.length

                ActionButton {
                    required property int index
                    readonly property var offer: root.volume.actions[index] ?? ["", ""]

                    quiet: index > 0 || root.volume.actions.length > 1 || offer[0] === "lock"
                    enabled: !root.busy
                    text: offer[1]
                    // L'action faite, ce bouton disparaît : la ligne garde le clavier.
                    onClicked: {
                        root.forceActiveFocus(visualFocus ? Qt.TabFocusReason : Qt.MouseFocusReason);
                        root.act(offer[0]);
                    }
                }
            }
        }
    }
}
