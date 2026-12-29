pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../services"
import "../theme"

// Choix dans une liste déroulante : [valeur, libellé].
AbstractButton {
    id: root

    property var choices: []
    property var current: null
    property string label: ""

    signal picked(var value)

    text: choices.find(choice => choice[0] === current)?.[1] ?? ""
    implicitHeight: 30
    leftPadding: 10
    rightPadding: 6
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.role: Accessible.ComboBox
    Accessible.name: label + " : " + text
    onClicked: menu.open()

    HoverHandler { cursorShape: Qt.PointingHandCursor }

    background: Rectangle {
        radius: Theme.radius
        color: root.hovered ? Theme.controlHover : Theme.control

        FocusRing { visible: root.visualFocus }
    }
    contentItem: RowLayout {
        spacing: 6

        UiText {
            text: root.label
            muted: true
            font.pixelSize: Theme.fontSizeSmall
        }
        UiText {
            Layout.fillWidth: true
            text: root.text
            font.features: ({ tnum: 1 })
        }
        Glyph {
            size: 13
            text: Glyphs.expand
            color: Theme.textMuted
        }
    }

    Popup {
        id: menu
        y: root.height + 4
        margins: Theme.spacingSm
        width: Math.max(root.width, 250)
        padding: 6
        focus: true
        onOpened: {
            list.currentIndex = Math.max(0, root.choices.findIndex(choice => choice[0] === root.current));
            list.forceActiveFocus(Qt.TabFocusReason);
        }
        onClosed: root.forceActiveFocus(Qt.TabFocusReason)

        background: Rectangle {
            radius: Theme.radius
            color: Theme.control
        }
        contentItem: ListView {
            id: list
            implicitHeight: Math.min(300, contentHeight)
            model: root.choices.length
            clip: true
            highlightMoveDuration: 0
            Keys.onReturnPressed: currentItem.click()
            Keys.onEnterPressed: currentItem.click()

            delegate: ChoiceRow {
                required property int index

                width: ListView.view.width
                focus: ListView.isCurrentItem
                text: root.choices[index]?.[1] ?? ""
                current: root.choices[index]?.[0] === root.current
                onClicked: {
                    menu.close();
                    root.picked(root.choices[index][0]);
                }
            }
        }
    }
}
