import QtQuick
import QtQuick.Controls.Basic
import "../theme"

// Bouton. `primary` : l'action attendue ; `danger` : sans retour ; `quiet` : sans fond au repos.
AbstractButton {
    id: root

    property bool primary: false
    property bool danger: false
    property bool quiet: false
    property string glyph: ""
    readonly property bool lit: hovered || pressed
    readonly property color ink: primary || danger ? Theme.accentInk : quiet && !lit ? Theme.textSecondary : Theme.textPrimary

    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    leftPadding: 13
    rightPadding: 13
    implicitHeight: 30
    opacity: enabled ? 1 : 0.4
    Accessible.name: text

    HoverHandler { cursorShape: Qt.PointingHandCursor }

    background: Rectangle {
        radius: Theme.radius
        color: root.danger ? (root.lit ? Qt.lighter(Theme.danger, 1.08) : Theme.danger)
            : root.primary ? (root.lit ? Theme.accentHover : Theme.accent)
            : root.quiet && !root.lit ? "transparent"
            : root.lit ? Theme.controlHover : Theme.control

        Behavior on color { ColorAnimation { duration: Theme.animDuration } }

        FocusRing {
            anchors.margins: root.primary || root.danger ? -3 : 0
            radius: Theme.radius - anchors.margins
            visible: root.visualFocus
        }
    }

    contentItem: Row {
        spacing: 6

        Glyph {
            visible: root.glyph !== ""
            anchors.verticalCenter: parent.verticalCenter
            size: 14
            text: root.glyph
            color: root.ink
        }
        UiText {
            visible: text !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: root.text
            color: root.ink
            font.weight: root.primary || root.danger ? Font.Medium : Font.Normal
        }
    }
}
