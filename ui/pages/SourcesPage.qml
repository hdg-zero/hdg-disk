pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"

// Caches, journaux, conteneurs et paquets inutiles, avec leur nettoyage.
FocusScope {
    id: root

    readonly property var view: Bridge.sources
    readonly property bool empty: (view?.count ?? 0) === 0
    readonly property bool waiting: empty && Bridge.frame.progress !== null

    function edit() {
        filter.forceActiveFocus(Qt.ShortcutFocusReason);
    }

    function back() {
        return false;
    }

    ScrollColumn {
        id: column
        focus: true
        anchors.fill: parent

        PageTitle {
            title: qsTr("Sources")

            FilterField {
                id: filter
                room: root.width
                visible: !root.empty
                onFinished: column.forceActiveFocus()
            }
        }
        Notice {
            visible: root.empty
            glyph: root.waiting ? Glyphs.scan : Glyphs.views.sources
            heading: root.waiting ? qsTr("Analyse en cours") : qsTr("Aucune source détectée")
            detail: root.waiting ? qsTr("Les résultats s'affichent à la fin du scan.")
                : qsTr("Un scan recense les caches, journaux, conteneurs et paquets inutiles.")
        }
        Facts {
            visible: !root.empty
            facts: root.empty ? [] : [
                { label: qsTr("Espace identifié"), value: root.view.total, tone: "primary" },
                { label: qsTr("Sources"), value: root.view.count, tone: "primary" }
            ]
        }
        ShareBar {
            visible: !root.empty
            shares: root.view?.categories ?? []
            current: root.view?.category ?? null
            everything: qsTr("Toutes")
            total: root.view?.total ?? ""
            onPicked: id => Bridge.request("category", { id: id })
        }
        Notice {
            visible: !root.empty && root.view.rows.length === 0
            glyph: Glyphs.search
            heading: qsTr("Aucun résultat")
            detail: qsTr("Aucune source ne correspond à ce filtre.")
        }
        ColumnLayout {
            visible: !root.empty
            Layout.fillWidth: true
            spacing: 2

            Repeater {
                model: root.view?.rows.length ?? 0

                SourceRow {
                    required property int index
                    readonly property var live: root.view?.rows[index]

                    onLiveChanged: if (live) source = live
                    scan: root.view?.scan ?? 0
                }
            }
        }
    }
}
