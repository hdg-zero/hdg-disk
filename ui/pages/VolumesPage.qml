pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Disques, volumes et santé.
FocusScope {
    id: root

    readonly property var view: Bridge.volumes
    readonly property bool busy: (view?.running ?? null) !== null
    readonly property var drives: view?.drives ?? []
    readonly property var others: view?.others ?? []
    readonly property var blank: ({ id: "", name: "", detail: "", ejectable: false, smart: false, health: null, volumes: [] })

    function edit() {}

    function back() {
        if ((view?.prompt ?? null) === null) {
            return false;
        }
        Bridge.request("cancel-unlock");
        return true;
    }

    ScrollColumn {
        id: column
        focus: true
        anchors.fill: parent

        PageTitle { title: qsTr("Volumes") }
        Banner {
            text: root.view?.running ?? ""
            busy: true
            closable: false
        }
        Banner {
            text: root.view?.outcome?.[0] ?? ""
            tint: root.view?.outcome?.[1] ? Theme.success : Theme.danger
            onDismissed: Bridge.request("dismiss", { notice: "volumes" })
        }
        Notice {
            visible: (root.view?.error ?? null) !== null
            glyph: Glyphs.warning
            heading: qsTr("Disques inaccessibles")
            detail: root.view?.error ?? ""
        }
        ActionButton {
            readonly property bool navigable: true

            visible: (root.view?.error ?? null) !== null
            Layout.alignment: Qt.AlignHCenter
            primary: true
            text: qsTr("Réessayer")
            onClicked: Bridge.request("retry-volumes")
        }
        Spinner { visible: root.view === null || (!root.view.ready && root.view.error === null) }
        Notice {
            visible: (root.view?.ready ?? false) && root.view.error === null && root.drives.length + root.others.length === 0
            glyph: Glyphs.views.volumes
            heading: qsTr("Aucun disque")
            detail: qsTr("UDisks2 ne publie aucun disque sur ce système.")
        }
        Repeater {
            model: root.view?.error ? 0 : root.drives.length

            DriveCard {
                required property int index

                drive: root.drives[index] ?? root.blank
                busy: root.busy
                prompt: root.view?.prompt ?? null
                onTyped: Qt.callLater(column.forceActiveFocus)
            }
        }
        DriveCard {
            visible: !root.view?.error && root.others.length > 0
            drive: Object.assign({}, root.blank, { name: qsTr("Autres volumes"), volumes: root.others })
            busy: root.busy
            prompt: root.view?.prompt ?? null
            onTyped: Qt.callLater(column.forceActiveFocus)
        }
    }
}
