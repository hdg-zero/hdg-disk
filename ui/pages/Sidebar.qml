pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Barre latérale : les vues, le journal et le service administrateur. Étroite, elle ne garde que les
// pictogrammes.
ColumnLayout {
    id: root

    property bool compact: false
    property var views: []

    spacing: Theme.spacingXs

    RowLayout {
        Layout.topMargin: Theme.spacingLg
        Layout.leftMargin: root.compact ? 14 : Theme.spacingLg
        Layout.bottomMargin: Theme.spacingMd
        spacing: 10

        Logo {}
        UiText {
            visible: !root.compact
            text: "hdg-disk"
            font.pixelSize: Theme.fontSizeHeading
            font.weight: Font.Medium
        }
    }
    Repeater {
        model: root.views

        NavItem {
            required property var modelData

            Layout.leftMargin: 12
            implicitWidth: root.compact ? 36 : 176
            glyph: Glyphs.views[modelData.name]
            text: modelData.title
            count: Bridge.frame.counts[modelData.name] ?? ""
            current: Bridge.frame.view === modelData.name
            compact: root.compact
            onClicked: Bridge.request("show", { view: modelData.name })
        }
    }
    Item { Layout.fillHeight: true }
    NavItem {
        Layout.leftMargin: 12
        implicitWidth: root.compact ? 36 : 176
        glyph: Glyphs.journal
        text: qsTr("Journal")
        current: Bridge.log !== null
        compact: root.compact
        onClicked: Bridge.request("journal", { on: !current })
    }
    AbstractButton {
        id: helper

        readonly property string status: Bridge.frame.helper ? qsTr("Helper actif") : qsTr("Helper inactif")

        Layout.leftMargin: 12
        Layout.bottomMargin: 12
        implicitWidth: root.compact ? 36 : 176
        implicitHeight: 28
        focusPolicy: Qt.StrongFocus
        hoverEnabled: true
        Accessible.name: status
        onClicked: Bridge.request("probe-helper")

        HoverHandler { cursorShape: Qt.PointingHandCursor }
        Tip {
            visible: helper.hovered
            text: qsTr("%1 · hdg-disk %2\nService des nettoyages administrateur. Cliquer pour revérifier.")
                .arg(helper.status).arg(Bridge.frame.version)
        }

        background: Rectangle {
            radius: Theme.radius
            color: "transparent"

            FocusRing { visible: helper.visualFocus }
        }
        contentItem: Item {
            Dot {
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                color: Bridge.frame.helper ? Theme.success : Theme.dim
            }
            UiText {
                visible: !root.compact
                x: 42
                anchors.verticalCenter: parent.verticalCenter
                text: helper.status
                muted: true
                font.pixelSize: Theme.fontSizeSmall
            }
            UiText {
                visible: !root.compact
                x: parent.width - width - 10
                anchors.verticalCenter: parent.verticalCenter
                text: Bridge.frame.version
                muted: true
                font.pixelSize: Theme.fontSizeSmall
            }
        }
    }
}
