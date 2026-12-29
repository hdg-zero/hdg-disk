pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Confirmation d'un nettoyage : ce qui sera exécuté, tel que le pont l'a simulé. La fenêtre ne renvoie
// que le numéro de cette simulation.
Modal {
    id: root

    readonly property var plan: Bridge.cleanup
    // Le contenu reste lisible pendant que la question s'efface.
    property var shown: ({
        plan: 0, phase: "simulating", title: "", facts: [], commands: [], details: "", refused: [], failures: [],
        permanent: null, runnable: false
    })
    readonly property bool executing: shown.phase === "executing"

    onPlanChanged: if (plan !== null) shown = plan
    onOpenChanged: if (open) cancel.forceActiveFocus(Qt.TabFocusReason)

    open: plan !== null
    title: shown.title
    onDismissed: Bridge.request("cancel-cleanup")

    Spinner { visible: root.shown.phase === "simulating" }
    Paragraph {
        text: root.shown.failures.join("\n")
        color: Theme.danger
    }
    Facts { facts: root.shown.facts }
    ColumnLayout {
        visible: root.shown.commands.length > 0
        Layout.fillWidth: true
        spacing: 0

        UiText {
            text: qsTr("Commande exécutée")
            muted: true
            font.pixelSize: Theme.fontSizeSmall
        }
        CopyRow {
            Layout.leftMargin: -Theme.spacingSm
            Layout.rightMargin: -Theme.spacingSm
            text: root.shown.commands.join("\n")
            wrapped: true
        }
    }
    Paragraph {
        text: root.shown.details
        color: Theme.textSecondary
    }
    Paragraph {
        text: root.shown.refused.join("\n")
        color: Theme.warning
    }
    AbstractButton {
        id: permanent
        visible: root.shown.permanent !== null
        enabled: root.shown.phase === "ready"
        Layout.fillWidth: true
        padding: 4
        focusPolicy: Qt.StrongFocus
        Accessible.role: Accessible.CheckBox
        Accessible.name: text
        Accessible.checked: root.shown.permanent === true
        text: qsTr("Supprimer définitivement, sans passer par la corbeille")
        onClicked: Bridge.request("permanent", { on: root.shown.permanent !== true })

        HoverHandler { cursorShape: Qt.PointingHandCursor }

        background: Rectangle {
            radius: Theme.radius
            color: "transparent"

            FocusRing { visible: permanent.visualFocus }
        }
        contentItem: RowLayout {
            Glyph {
                size: 16
                text: root.shown.permanent === true ? Glyphs.marked : Glyphs.unmarked
                color: root.shown.permanent === true ? Theme.danger : Theme.textMuted
            }
            UiText {
                Layout.fillWidth: true
                text: permanent.text
                secondary: true
                wrapMode: Text.Wrap
            }
        }
    }

    actions: [
        Spinner { visible: root.executing },
        UiText {
            visible: root.executing
            text: qsTr("Exécution en cours")
            secondary: true
        },
        ActionButton {
            id: cancel
            visible: !root.executing
            focus: true
            quiet: true
            text: qsTr("Annuler")
            onClicked: root.dismissed()
            Keys.onRightPressed: run.forceActiveFocus(Qt.TabFocusReason)
        },
        ActionButton {
            id: run
            visible: !root.executing
            enabled: root.shown.runnable
            primary: true
            danger: root.shown.permanent === true
            text: danger ? qsTr("Supprimer définitivement") : qsTr("Exécuter")
            onClicked: Bridge.request("execute", { plan: root.shown.plan })
            Keys.onLeftPressed: cancel.forceActiveFocus(Qt.TabFocusReason)
        }
    ]

    component Paragraph: UiText {
        visible: text !== ""
        Layout.fillWidth: true
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
    }
}
