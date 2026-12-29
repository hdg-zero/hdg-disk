import QtQuick
import QtQuick.Controls.Basic
import "../theme"

// Infobulle. Elle montre souvent un chemin : il est coupé s'il le faut, et jamais interprété.
ToolTip {
    id: root

    delay: 500
    margins: Theme.spacingSm
    contentWidth: Math.min(label.implicitWidth, (parent?.Window.width ?? 400) - 4 * Theme.spacingSm)
    background: Rectangle {
        radius: Theme.radius
        color: Theme.controlHover
    }
    contentItem: UiText {
        id: label
        text: root.text
        font.pixelSize: Theme.fontSizeSmall
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
    }
}
