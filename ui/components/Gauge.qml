import QtQuick
import "../theme"

// Part d'un tout.
Rectangle {
    id: root

    property real ratio: 0
    property color tint: Theme.accent

    implicitWidth: 60
    implicitHeight: 4
    radius: 2
    color: Theme.control

    Rectangle {
        width: Math.max(2, Math.min(1, root.ratio) * parent.width)
        height: parent.height
        radius: 2
        color: root.tint
        visible: root.ratio > 0
    }
}
