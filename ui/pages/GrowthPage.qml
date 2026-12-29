pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Comparaison de deux scans du même dossier.
FocusScope {
    id: root

    readonly property var view: Bridge.growth

    function edit() {}

    function back() {
        return false;
    }

    function compare(old, recent) {
        Bridge.request("compare", { old: old, new: recent });
    }

    ScrollColumn {
        focus: true
        anchors.fill: parent
        scrolls: true

        PageTitle { title: qsTr("Croissance") }
        Notice {
            visible: root.view === null
            glyph: Glyphs.views.growth
            heading: qsTr("Historique insuffisant")
            detail: qsTr("La comparaison demande au moins deux scans du même dossier.")
        }
        Flow {
            visible: root.view !== null
            Layout.fillWidth: true
            spacing: Theme.spacingSm

            Picker {
                width: Math.min(parent.width, 270)
                label: qsTr("Avant")
                choices: root.view?.scans ?? []
                current: root.view?.old
                onPicked: value => root.compare(value, root.view.new)
            }
            Picker {
                width: Math.min(parent.width, 270)
                label: qsTr("Après")
                choices: root.view?.scans ?? []
                current: root.view?.new
                onPicked: value => root.compare(root.view.old, value)
            }
        }
        Facts { facts: root.view?.facts ?? [] }
        GrowthChart {
            visible: chart !== null
            Layout.fillWidth: true
            plotHeight: Math.max(180, root.height * 0.3)
            chart: root.view?.chart ?? null
        }
        GridLayout {
            visible: root.view !== null
            Layout.fillWidth: true
            columns: width > 700 ? 2 : 1
            uniformCellWidths: true
            columnSpacing: Theme.spacingXl
            rowSpacing: Theme.spacingLg

            Changes {
                title: qsTr("Par programme")
                changes: root.view?.owners ?? []
            }
            Changes {
                title: qsTr("Par dossier")
                changes: root.view?.folders ?? []
                paths: true
            }
        }
    }

    component Changes: Section {
        id: list

        property var changes: []
        property bool paths: false

        Layout.alignment: Qt.AlignTop

        UiText {
            visible: list.changes.length === 0
            text: qsTr("Aucun changement")
            muted: true
        }
        Repeater {
            model: list.changes.length

            RowLayout {
                id: change
                required property int index
                readonly property var value: list.changes[index] ?? { name: "", hint: "", delta: "", tone: "" }

                Layout.fillWidth: true
                spacing: Theme.spacingSm

                HoverHandler { id: pointer }
                Tip {
                    visible: pointer.hovered
                    text: change.value.hint
                }

                UiText {
                    Layout.fillWidth: true
                    text: change.value.name
                    secondary: list.paths
                    elide: list.paths ? Text.ElideMiddle : Text.ElideRight
                }
                UiText {
                    text: change.value.delta
                    color: Theme.tone(change.value.tone)
                    font.features: ({ tnum: 1 })
                }
            }
        }
    }
}
