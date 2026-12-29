pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Contenu d'un dossier, en liste et en carte.
FocusScope {
    id: root

    readonly property var view: Bridge.tree
    readonly property bool waiting: view === null && Bridge.frame.progress !== null
    readonly property var marked: view?.marked ?? null
    readonly property bool wide: width >= 700
    // Dans une fenêtre étroite, la carte remplace la liste.
    property bool mapped: false
    readonly property var crumbs: view?.crumbs ?? []
    readonly property var current: list.row(list.currentIndex)
    readonly property int node: current?.node ?? -1

    function edit() {}

    function back() {
        const was = mapped && !wide;
        mapped = false;
        return was;
    }

    function ask(method, node) {
        Bridge.request(method, { node: node, scan: view.scan });
    }

    function enter() {
        if (current?.kind === "folder") {
            ask("enter", node);
        }
    }

    function up() {
        Bridge.request("up");
    }

    function trash() {
        if (marked === null && node >= 0) {
            ask("mark", node);
        }
        Bridge.request("trash-marks", {});
    }

    onNodeChanged: point()
    onActiveFocusChanged: if (activeFocus) Qt.callLater(list.take)

    function point() {
        if (view !== null && map.hovered < 0) {
            ask("point", node >= 0 ? node : null);
        }
    }

    // Chaque dossier ouvert désigne sa ligne de départ.
    readonly property int visit: view?.visit ?? 0
    onVisitChanged: Qt.callLater(() => {
        list.currentIndex = root.view?.cursor ?? 0;
        list.positionViewAtIndex(list.currentIndex, ListView.Center);
        list.ask();
    })

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: root.width > 620 ? Theme.spacingXl : Theme.spacingLg
        anchors.rightMargin: root.width > 620 ? Theme.spacingXl : Theme.spacingSm
        anchors.topMargin: Theme.spacingSm
        anchors.bottomMargin: Theme.spacingMd
        spacing: Theme.spacingSm

        PageTitle {
            title: qsTr("Arborescence")

            IconButton {
                visible: !root.wide && root.view !== null
                glyph: root.mapped ? Glyphs.list : Glyphs.map
                text: root.mapped ? qsTr("Liste (C)") : qsTr("Carte (C)")
                onClicked: root.mapped = !root.mapped
            }
        }
        Notice {
            visible: root.view === null
            glyph: root.waiting ? Glyphs.scan : Glyphs.views.tree
            heading: root.waiting ? qsTr("Analyse en cours") : qsTr("Aucun dossier analysé")
            detail: root.waiting ? qsTr("Les résultats s'affichent à la fin du scan.")
                : qsTr("Un scan permet d'explorer les dossiers et leur taille.")
        }

        RowLayout {
            visible: root.view !== null
            Layout.fillWidth: true
            spacing: Theme.spacingXs

            IconButton {
                Layout.leftMargin: -6
                enabled: root.crumbs.length > 1
                opacity: enabled ? 1 : 0.35
                glyph: Glyphs.up
                text: qsTr("Dossier parent (Retour arrière)")
                onClicked: root.up()
            }
            // Le début d'un long chemin laisse sa place à la fin.
            Item {
                Layout.fillWidth: true
                implicitHeight: 30
                clip: true

                Row {
                    x: Math.min(0, parent.width - width)
                    height: parent.height

                    Repeater {
                        model: root.crumbs.length

                        Row {
                            id: crumb
                            required property int index
                            readonly property var place: root.crumbs[index] ?? [0, ""]
                            readonly property bool last: index === root.crumbs.length - 1

                            height: parent.height

                            Glyph {
                                visible: crumb.index > 0
                                anchors.verticalCenter: parent.verticalCenter
                                size: 12
                                text: Glyphs.next
                                color: Theme.dim
                            }
                            AbstractButton {
                                id: link
                                anchors.verticalCenter: parent.verticalCenter
                                enabled: !crumb.last
                                focusPolicy: enabled ? Qt.TabFocus : Qt.NoFocus
                                hoverEnabled: true
                                padding: 4
                                text: crumb.place[1]
                                onClicked: root.ask("enter", crumb.place[0])

                                HoverHandler { cursorShape: link.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

                                background: Rectangle {
                                    radius: Theme.radius
                                    color: link.hovered ? Theme.surface : "transparent"

                                    FocusRing { visible: link.visualFocus }
                                }
                                contentItem: UiText {
                                    text: link.text
                                    muted: !crumb.last && !link.hovered
                                }
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            visible: root.marked !== null
            Layout.fillWidth: true
            spacing: Theme.spacingXs

            Glyph {
                size: 15
                text: Glyphs.marked
                color: Theme.accent
            }
            UiText {
                Layout.fillWidth: true
                text: root.marked === null ? "" : qsTr("%1 marqué(s), %2").arg(root.marked[0]).arg(root.marked[1])
                secondary: true
            }
            ActionButton {
                quiet: true
                text: qsTr("Effacer")
                onClicked: Bridge.request("clear-marks")
            }
            ActionButton {
                glyph: Glyphs.trash
                text: qsTr("Corbeille")
                onClicked: root.trash()
            }
        }

        RowLayout {
            visible: root.view !== null
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Theme.spacingLg

            RowList {
                id: list

                visible: root.wide || !root.mapped
                focus: true
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                model: root.view?.count ?? 0
                rows: root.view?.rows ?? []
                first: root.view?.first ?? 0
                Keys.onReturnPressed: root.enter()
                Keys.onEnterPressed: root.enter()
                Keys.onRightPressed: root.enter()
                Keys.onSpacePressed: if (root.node >= 0) root.ask("mark", root.node)

                delegate: Item {
                    id: row

                    required property int index
                    readonly property var entry: list.row(index)
                    readonly property bool folder: entry?.kind === "folder"

                    width: ListView.view.width - 12
                    height: 30

                    Rectangle {
                        anchors.fill: parent
                        radius: Theme.radius
                        color: row.ListView.isCurrentItem ? Theme.control
                            : row.entry?.marked || pointer.containsMouse ? Theme.surface : "transparent"

                        FocusRing { visible: row.activeFocus }
                    }
                    MouseArea {
                        id: pointer
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: row.folder || mouseX < 32 ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: mouse => {
                            list.currentIndex = row.index;
                            list.take();
                            if (row.entry === null) {
                                return;
                            }
                            if (mouse.x < 32) {
                                root.ask("mark", row.entry.node);
                            } else if (row.folder) {
                                root.ask("enter", row.entry.node);
                            }
                        }
                    }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 6
                        anchors.rightMargin: Theme.spacingSm
                        spacing: Theme.spacingSm
                        visible: row.entry !== null

                        Glyph {
                            size: 14
                            text: row.entry?.marked ? Glyphs.marked : Glyphs.unmarked
                            color: row.entry?.marked ? Theme.accent : Theme.dim
                        }
                        Glyph {
                            size: 14
                            text: Glyphs.kinds[row.entry?.kind] ?? ""
                            color: row.folder ? Theme.textSecondary : Theme.textMuted
                        }
                        UiText {
                            Layout.fillWidth: true
                            text: row.entry?.name ?? ""
                            secondary: !row.folder
                            elide: Text.ElideMiddle
                        }
                        Gauge {
                            visible: row.width > 340
                            implicitWidth: Math.max(60, row.width * 0.5 - 150)
                            ratio: row.entry?.ratio ?? 0
                        }
                        UiText {
                            Layout.preferredWidth: 72
                            horizontalAlignment: Text.AlignRight
                            text: row.entry?.size ?? ""
                            font.features: ({ tnum: 1 })
                        }
                    }
                }
            }
            Treemap {
                id: map
                visible: root.wide || root.mapped
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                current: root.node
                onHoveredChanged: hovered >= 0 ? root.ask("point", hovered) : root.point()
                onEntered: node => root.ask("enter", node)
                onFinished: root.up()
            }
        }
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Backspace || event.key === Qt.Key_Left) {
            up();
        } else if (event.key === Qt.Key_Delete) {
            trash();
        } else if (event.key === Qt.Key_C && !wide && event.modifiers === Qt.NoModifier) {
            mapped = !mapped;
        } else {
            return;
        }
        event.accepted = true;
    }
}
