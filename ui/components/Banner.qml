import QtQuick
import QtQuick.Layouts
import "../services"
import "../theme"

// Message en tête de page, avec ses actions.
Rectangle {
    id: root

    property string text: ""
    property color tint: Theme.accent
    property bool busy: false
    property bool closable: true
    default property alias actions: actions.data

    signal dismissed()

    visible: text !== ""
    Layout.fillWidth: true
    implicitHeight: content.implicitHeight + 16
    radius: Theme.radius
    color: Theme.surface
    Accessible.role: Accessible.AlertMessage
    Accessible.name: text

    RowLayout {
        id: content
        x: 12
        y: 8
        width: parent.width - 18
        spacing: Theme.spacingSm

        Spinner {
            visible: root.busy
            size: 14
        }
        Dot {
            visible: !root.busy
            color: root.tint
        }
        UiText {
            Layout.fillWidth: true
            text: root.text
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            maximumLineCount: 6
        }
        RowLayout {
            id: actions
            spacing: 2
        }
        IconButton {
            visible: root.closable
            glyph: Glyphs.close
            text: qsTr("Fermer")
            onClicked: root.dismissed()
        }
    }
}
