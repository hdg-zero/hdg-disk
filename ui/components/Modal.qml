import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../theme"

// Question posée au-dessus du reste. Un clic sur le voile, comme Échap, l'abandonne. Son contenu
// défile avec les flèches s'il ne tient pas.
FocusScope {
    id: root

    property bool open: false
    property string title: ""
    default property alias content: body.data
    property alias actions: actions.data
    readonly property int margin: width > 620 ? Theme.spacingXl : Theme.spacingSm

    signal dismissed()

    anchors.fill: parent
    visible: opacity > 0
    enabled: open
    opacity: open ? 1 : 0

    Behavior on opacity { NumberAnimation { duration: Theme.animDuration } }

    function scroll(delta) {
        view.contentY = Math.max(0, Math.min(view.contentHeight - view.height, view.contentY + delta));
    }

    Keys.onEscapePressed: dismissed()
    Keys.onDownPressed: scroll(50)
    Keys.onUpPressed: scroll(-50)
    Keys.onPressed: event => {
        if (event.key === Qt.Key_PageDown || event.key === Qt.Key_PageUp) {
            scroll(event.key === Qt.Key_PageDown ? view.height : -view.height);
            event.accepted = true;
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.scrim
        // Rien ne doit traverser le voile.
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.AllButtons
            onClicked: root.dismissed()
            onWheel: event => event.accepted = true
        }
    }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - 2 * root.margin, 600)
        height: Math.min(parent.height - 2 * root.margin, frame.implicitHeight + 40)
        radius: Theme.radiusModal
        color: Theme.surface
        Accessible.role: Accessible.Dialog
        Accessible.name: root.title

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
        }

        ColumnLayout {
            id: frame
            anchors.fill: parent
            anchors.margins: Theme.spacingLg
            spacing: Theme.spacingMd

            UiText {
                Layout.fillWidth: true
                text: root.title
                font.pixelSize: Theme.fontSizeHeading
                font.weight: Font.Medium
                wrapMode: Text.Wrap
                maximumLineCount: 3
            }
            Flickable {
                id: view
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: body.implicitHeight
                contentHeight: body.implicitHeight
                boundsBehavior: Flickable.StopAtBounds
                clip: true

                ScrollBar.vertical: ScrollBar {
                    id: bar
                    width: 7
                    contentItem: Rectangle {
                        radius: 3
                        color: Theme.controlHover
                        visible: bar.size < 1
                    }
                }

                ColumnLayout {
                    id: body
                    width: view.width - (view.contentHeight > view.height ? 12 : 0)
                    spacing: Theme.spacingMd
                }
            }
            RowLayout {
                id: actions
                Layout.alignment: Qt.AlignRight
                spacing: Theme.spacingSm
            }
        }
    }
}
