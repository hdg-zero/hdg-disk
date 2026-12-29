pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Espace attribué à chaque programme, et ses emplacements.
FocusScope {
    id: root

    readonly property var view: Bridge.programs
    readonly property bool waiting: view === null && Bridge.frame.progress !== null
    readonly property bool wide: width >= 760
    // Dans une fenêtre étroite, le détail remplace la liste.
    property bool opened: false
    readonly property bool alone: opened && !wide && (view?.details ?? null) !== null

    function edit() {
        opened = false;
        list.positionViewAtBeginning();
        (list.headerItem as Header).edit();
    }

    function back() {
        const was = alone;
        opened = false;
        list.take();
        return was;
    }

    function select(index) {
        Bridge.request("select", { row: index, scan: view.scan });
    }

    onActiveFocusChanged: if (activeFocus && !alone && !list.activeFocus && !side.activeFocus) list.take()

    component Header: FocusScope {
        id: header

        function edit() {
            filter.forceActiveFocus(Qt.ShortcutFocusReason);
        }

        width: ListView.view.width - 14
        height: heading.implicitHeight + Theme.spacingSm + Theme.spacingMd

        ColumnLayout {
            id: heading
            // Retrait des lignes, dont le fond déborde du texte.
            x: Theme.spacingSm
            y: Theme.spacingSm
            width: parent.width - 2 * Theme.spacingSm
            spacing: Theme.spacingLg

            PageTitle {
                title: qsTr("Programmes")

                FilterField {
                    id: filter
                    room: root.width
                    focus: true
                    visible: (root.view?.known ?? 0) > 0
                    onFinished: list.take()
                }
            }
            Facts {
                visible: root.view !== null
                facts: root.view === null ? [] : [
                    { label: qsTr("Espace analysé"), value: root.view.total, tone: "primary" },
                    { label: qsTr("Attribué"), value: root.view.attributed, tone: "primary" },
                    { label: qsTr("Programmes"), value: root.view.known, tone: "primary" }
                ]
            }
            ShareBar {
                visible: root.view !== null
                shares: root.view?.layers ?? []
                current: root.view?.layer ?? null
                everything: qsTr("Tous")
                total: root.view?.total ?? ""
                // Les orphelins n'ont par définition aucun programme à lister.
                fixed: "orphans"
                onPicked: id => Bridge.request("layer", { id: id })
            }
            Notice {
                visible: (root.view?.count ?? 0) === 0
                glyph: root.waiting ? Glyphs.scan : root.view === null ? Glyphs.views.programs : Glyphs.search
                heading: root.waiting ? qsTr("Analyse en cours")
                    : root.view === null ? qsTr("Aucune attribution")
                    : root.view.known === 0 ? qsTr("Aucun programme reconnu") : qsTr("Aucun résultat")
                detail: root.waiting ? qsTr("Les résultats s'affichent à la fin du scan.")
                    : root.view === null ? qsTr("Un scan rattache chaque fichier à son paquet, son projet ou son application.")
                    : root.view.known === 0 ? qsTr("Rien dans ce dossier n'a pu être rattaché à un programme.")
                    : qsTr("Aucun programme ne correspond à ce filtre.")
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: root.alone ? 0 : (root.width > 620 ? Theme.spacingXl : Theme.spacingLg) - Theme.spacingSm
        anchors.rightMargin: root.alone ? 0 : root.wide ? Theme.spacingLg : 6
        spacing: Theme.spacingLg

        RowList {
            id: list

            readonly property int selected: root.view?.selected ?? 0

            visible: !root.alone
            Layout.fillWidth: true
            Layout.fillHeight: true
            focus: true
            model: root.view?.count ?? 0
            rows: root.view?.rows ?? []
            first: root.view?.first ?? 0
            header: Header {}
            onSelectedChanged: if (currentIndex !== selected) currentIndex = selected
            onMoved: index => root.select(index)
            Keys.onReturnPressed: event => {
                event.accepted = !above;
                if (!above) {
                    root.opened = true;
                }
            }
            Keys.onRightPressed: if (!above) root.opened = true

            delegate: Item {
                id: row

                required property int index
                readonly property var program: list.row(index)
                readonly property bool compact: width < 420

                width: ListView.view.width - 14
                height: 34
                Keys.onBacktabPressed: list.rise()

                Rectangle {
                    anchors.fill: parent
                    radius: Theme.radius
                    color: row.ListView.isCurrentItem ? Theme.control : pointer.containsMouse ? Theme.surface : "transparent"

                    FocusRing { visible: row.activeFocus }
                }
                MouseArea {
                    id: pointer
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        list.currentIndex = row.index;
                        list.take();
                        root.select(row.index);
                        root.opened = true;
                    }
                }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.spacingSm
                    anchors.rightMargin: Theme.spacingSm
                    spacing: 10
                    visible: row.program !== null

                    Dot { color: Theme.tone(row.program?.tone) }
                    UiText {
                        Layout.fillWidth: true
                        text: row.program?.name ?? ""
                    }
                    Gauge {
                        visible: !row.compact
                        implicitWidth: Math.max(52, row.width * 0.55 - 270)
                        ratio: row.program?.ratio ?? 0
                    }
                    UiText {
                        visible: !row.compact
                        Layout.preferredWidth: 46
                        horizontalAlignment: Text.AlignRight
                        text: row.program?.share ?? ""
                        muted: true
                        font.pixelSize: Theme.fontSizeSmall
                        font.features: ({ tnum: 1 })
                    }
                    UiText {
                        visible: !row.compact
                        Layout.preferredWidth: 78
                        horizontalAlignment: Text.AlignRight
                        text: row.program?.growth?.[0] ?? ""
                        color: Theme.tone(row.program?.growth?.[1])
                        font.pixelSize: Theme.fontSizeSmall
                        font.features: ({ tnum: 1 })
                    }
                    UiText {
                        Layout.preferredWidth: 72
                        horizontalAlignment: Text.AlignRight
                        text: row.program?.size ?? ""
                        font.features: ({ tnum: 1 })
                    }
                }
            }
        }
        ProgramDetails {
            id: side
            visible: (root.wide || root.alone) && program !== null
            Layout.fillWidth: !root.wide
            Layout.preferredWidth: root.wide ? Math.max(260, root.width * 0.3) : -1
            Layout.fillHeight: true
            program: root.view?.details ?? null
            closable: !root.wide
            onReturned: root.back()
        }
    }
    onAloneChanged: if (activeFocus) {
        if (alone) {
            side.forceActiveFocus();
        } else {
            list.take();
        }
    }
}
