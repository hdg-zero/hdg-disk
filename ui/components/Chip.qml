import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../theme"

// Légende qui sert de filtre.
AbstractButton {
    id: root

    property bool current: false
    property color tint: "transparent"
    property string detail: ""

    implicitHeight: 28
    leftPadding: 9
    rightPadding: 9
    focusPolicy: enabled ? Qt.StrongFocus : Qt.NoFocus
    hoverEnabled: true
    Accessible.role: Accessible.RadioButton
    Accessible.name: text + " " + detail
    Accessible.checked: current

    HoverHandler { cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

    background: Rectangle {
        radius: Theme.radius
        color: root.current ? Theme.control : root.hovered ? Theme.surface : "transparent"

        FocusRing { visible: root.visualFocus }
    }
    contentItem: RowLayout {
        spacing: 6

        Dot {
            visible: root.tint.a > 0
            color: root.tint
        }
        UiText {
            text: root.text
            secondary: !root.current
            font.pixelSize: Theme.fontSizeSmall
        }
        UiText {
            text: root.detail
            muted: true
            font.pixelSize: Theme.fontSizeSmall
            font.features: ({ tnum: 1 })
        }
    }
}
