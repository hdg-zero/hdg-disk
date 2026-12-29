import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../theme"

// Champ de saisie d'une ligne. Son contour n'apparaît qu'avec le clavier.
TextField {
    id: root

    property string glyph: ""

    Layout.fillWidth: true
    implicitHeight: 32
    leftPadding: glyph === "" ? 10 : 32
    rightPadding: 10
    inputMethodHints: Qt.ImhNoPredictiveText
    selectByMouse: true
    color: Theme.textPrimary
    placeholderTextColor: Theme.textMuted
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentInk
    font.family: Theme.fontFamily
    font.pixelSize: Theme.fontSizeBody
    Accessible.name: placeholderText

    background: Rectangle {
        radius: Theme.radius
        color: Theme.control
        border.width: root.activeFocus ? 1 : 0
        border.color: Theme.accent
    }

    Glyph {
        visible: root.glyph !== ""
        x: 8
        anchors.verticalCenter: parent.verticalCenter
        size: 14
        text: root.glyph
        color: Theme.textMuted
    }
}
