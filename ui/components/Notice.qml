import QtQuick
import QtQuick.Layouts
import "../theme"

// Page vide : ce qui se passe, et l'action qui en sort.
ColumnLayout {
    id: root

    property string glyph: ""
    property string heading: ""
    property string detail: ""

    Layout.fillWidth: true
    spacing: Theme.spacingSm

    Glyph {
        Layout.topMargin: 60
        Layout.bottomMargin: Theme.spacingSm
        Layout.alignment: Qt.AlignHCenter
        text: root.glyph
        size: 30
        color: Theme.dim
    }
    UiText {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        text: root.heading
        font.pixelSize: Theme.fontSizeHeading
        font.weight: Font.Medium
        wrapMode: Text.Wrap
    }
    UiText {
        Layout.fillWidth: true
        Layout.bottomMargin: Theme.spacingMd
        visible: text !== ""
        horizontalAlignment: Text.AlignHCenter
        text: root.detail
        secondary: true
        wrapMode: Text.Wrap
    }
}
