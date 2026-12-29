import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import "../services"
import "../theme"

// Texte copié d'un clic : commande, chemin ou message.
AbstractButton {
    id: root

    property string value: text
    property string detail: ""
    property bool wrapped: false
    readonly property bool navigable: true

    Layout.fillWidth: true
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    leftPadding: Theme.spacingSm
    rightPadding: Theme.spacingSm
    topPadding: 5
    bottomPadding: 5
    Accessible.name: text
    Accessible.description: qsTr("Copier")
    onClicked: {
        Quickshell.clipboardText = value;
        copied.restart();
    }

    Timer { id: copied; interval: 1500 }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    Tip {
        visible: root.hovered && !root.wrapped
        text: root.value
    }

    background: Rectangle {
        radius: Theme.radius
        color: root.hovered ? Theme.control : "transparent"

        FocusRing { visible: root.visualFocus }
    }
    contentItem: RowLayout {
        spacing: Theme.spacingSm

        UiText {
            Layout.fillWidth: true
            text: root.text
            secondary: true
            font.family: Theme.monoFontFamily
            font.pixelSize: Theme.fontSizeSmall
            wrapMode: root.wrapped ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
            maximumLineCount: root.wrapped ? 400 : 1
            elide: root.wrapped ? Text.ElideNone : Text.ElideMiddle
        }
        UiText {
            visible: text !== ""
            text: root.detail
            secondary: true
            font.pixelSize: Theme.fontSizeSmall
            font.features: ({ tnum: 1 })
        }
        Glyph {
            Layout.alignment: Qt.AlignTop
            implicitHeight: 16
            opacity: root.hovered || root.visualFocus || copied.running ? 1 : 0.35
            size: 12
            text: copied.running ? Glyphs.check : Glyphs.copy
            color: copied.running ? Theme.success : Theme.textMuted
        }
    }
}
