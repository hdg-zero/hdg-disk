pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Carte d'un dossier : une surface par élément, à l'échelle de sa taille. Les rectangles viennent du
// pont, prêts à peindre. Un seul Canvas les dessine : des milliers d'éléments QML seraient trop lents
// sans carte graphique.
ColumnLayout {
    id: root

    readonly property var map: Bridge.map
    // Élément désigné dans la liste, et celui que survole la souris.
    property int current: -1
    property int hovered: -1

    signal entered(int node)
    signal finished()

    spacing: Theme.spacingSm
    onMapChanged: {
        hovered = -1;
        canvas.requestPaint();
    }

    function resize() {
        if (visible && canvas.width > 0 && canvas.height > 0) {
            Bridge.request("canvas", { width: canvas.width, height: canvas.height });
        }
    }

    function tile(node) {
        return node < 0 ? null : (map?.tiles ?? []).find(tile => tile[5] === node) ?? null;
    }

    Item {
        id: area
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true

        component Mark: Rectangle {
            property var tile: null

            visible: tile !== null
            x: tile?.[0] ?? 0
            y: tile?.[1] ?? 0
            width: tile?.[2] ?? 0
            height: tile?.[3] ?? 0
        }

        Canvas {
            id: canvas
            anchors.fill: parent
            renderTarget: Canvas.Image
            onWidthChanged: Qt.callLater(root.resize)
            onHeightChanged: Qt.callLater(root.resize)
            onVisibleChanged: Qt.callLater(root.resize)
            onPaint: {
                const context = getContext("2d");
                context.reset();
                let tint = -1;
                for (const tile of root.map?.tiles ?? []) {
                    if (tile[4] !== tint) {
                        tint = tile[4];
                        context.fillStyle = Theme.tints[tint];
                    }
                    context.fillRect(tile[0], tile[1], tile[2], tile[3]);
                }
            }
        }
        // Survol, puis ligne désignée au clavier.
        Mark {
            tile: root.tile(root.hovered)
            color: Qt.rgba(1, 1, 1, 0.12)
        }
        Mark {
            tile: root.tile(root.current)
            color: "transparent"
            border.width: 1
            border.color: Theme.accent
        }
        Repeater {
            model: root.map?.labels.length ?? 0

            Item {
                id: label
                required property int index
                readonly property var value: root.map?.labels[index] ?? [0, "", ""]
                readonly property var tile: root.map?.tiles[value[0]] ?? [0, 0, 0, 0, 0, 0]

                x: tile[0] + 7
                y: tile[1] + 5
                width: tile[2] - 12

                UiText {
                    width: parent.width
                    text: label.value[1]
                    font.pixelSize: Theme.fontSizeSmall
                }
                UiText {
                    visible: text !== ""
                    y: 16
                    width: parent.width
                    text: label.value[2]
                    secondary: true
                    font.pixelSize: 11
                }
            }
        }
        UiText {
            visible: Bridge.tree?.count === 0
            anchors.centerIn: parent
            text: qsTr("Dossier vide")
            muted: true
        }
        MouseArea {
            id: pointer
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            cursorShape: root.hovered >= 0 && Bridge.pointed?.folder ? Qt.PointingHandCursor : Qt.ArrowCursor
            onPositionChanged: mouse => root.hovered = hit(mouse.x, mouse.y)
            onExited: root.hovered = -1
            onClicked: mouse => {
                const node = hit(mouse.x, mouse.y);
                if (mouse.button === Qt.RightButton) {
                    root.finished();
                } else if (node >= 0) {
                    root.entered(node);
                }
            }

            function hit(x, y) {
                const found = (root.map?.tiles ?? []).find(tile =>
                    x >= tile[0] && x < tile[0] + tile[2] && y >= tile[1] && y < tile[1] + tile[3]);
                return found?.[5] ?? -1;
            }
        }
    }
    Item {
        Layout.fillWidth: true
        implicitHeight: 18

        UiText {
            width: parent.width - detail.width - Theme.spacingSm
            text: Bridge.pointed?.name ?? ""
            font.pixelSize: Theme.fontSizeSmall
            elide: Text.ElideMiddle
        }
        UiText {
            id: detail
            x: parent.width - width
            width: Math.min(implicitWidth, parent.width * 0.65)
            text: Bridge.pointed?.detail ?? ""
            muted: true
            font.pixelSize: Theme.fontSizeSmall
            font.features: ({ tnum: 1 })
        }
    }
}
