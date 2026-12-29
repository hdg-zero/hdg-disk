pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Détail d'un programme : mesures, principaux emplacements et correction de l'attribution.
ScrollColumn {
    id: root

    property var program: null
    property bool closable: false

    signal returned()

    PageTitle {
        title: root.program?.name ?? ""
        status: root.program?.origin ?? ""
        tint: Theme.tone(root.program?.tone)
        parentTitle: root.closable ? qsTr("Programmes") : ""
        onReturned: root.returned()
    }
    ColumnLayout {
        Layout.fillWidth: true
        spacing: 6

        Repeater {
            model: root.program?.facts.length ?? 0

            RowLayout {
                id: fact
                required property int index
                readonly property var value: root.program?.facts[index] ?? { label: "", value: "", tone: "" }

                UiText {
                    Layout.fillWidth: true
                    text: fact.value.label
                    muted: true
                }
                UiText {
                    text: fact.value.value
                    color: Theme.tone(fact.value.tone)
                    font.features: ({ tnum: 1 })
                }
            }
        }
    }
    Section {
        visible: (root.program?.paths.length ?? 0) > 0
        title: qsTr("Principaux emplacements")
        spacing: 0

        Repeater {
            model: root.program?.paths.length ?? 0

            CopyRow {
                required property int index
                readonly property var place: root.program?.paths[index] ?? ["", "", ""]

                Layout.leftMargin: -Theme.spacingSm
                Layout.rightMargin: -Theme.spacingSm
                text: place[0]
                value: place[1]
                detail: place[2]
            }
        }
    }
    Section {
        id: correction

        readonly property bool complete: folder.text.trim() !== "" && owner.text.trim() !== ""

        function save() {
            if (complete) {
                Bridge.request("alias", { folder: folder.text, program: owner.text });
            }
        }

        visible: root.program?.correctable ?? false
        title: qsTr("Corriger l'attribution")

        InputField {
            id: folder
            placeholderText: qsTr("Dossier, par exemple .mozilla")
            Keys.onReturnPressed: owner.forceActiveFocus(Qt.TabFocusReason)
        }
        InputField {
            id: owner
            placeholderText: qsTr("Programme")
            Keys.onReturnPressed: correction.save()
        }
        ActionButton {
            text: qsTr("Enregistrer")
            enabled: correction.complete
            onClicked: correction.save()
        }
        UiText {
            visible: text !== ""
            Layout.fillWidth: true
            text: root.program?.status ?? ""
            muted: true
            wrapMode: Text.Wrap
        }
    }

    // Un autre programme : la saisie commencée ne le concerne pas.
    readonly property string subject: program?.name ?? ""
    onSubjectChanged: {
        folder.clear();
        owner.clear();
        contentY = 0;
    }
}
