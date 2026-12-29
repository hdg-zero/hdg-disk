pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Dernières actions, telles que les a enregistrées le journal.
Rectangle {
    id: root

    readonly property var entries: Bridge.log ?? []

    color: Theme.surface
    onVisibleChanged: if (visible) column.forceActiveFocus()

    ScrollColumn {
        id: column
        anchors.fill: parent
        anchors.topMargin: Theme.spacingSm

        PageTitle {
            title: qsTr("Journal")

            IconButton {
                glyph: Glyphs.close
                text: qsTr("Fermer (J)")
                onClicked: Bridge.request("journal", { on: false })
            }
        }
        UiText {
            visible: root.entries.length === 0
            text: qsTr("Aucune action enregistrée.")
            muted: true
        }
        Repeater {
            model: root.entries.length

            ColumnLayout {
                id: entry
                required property int index
                readonly property var value: root.entries[index]
                    ?? { title: "", date: "", command: "", result: "", success: true }

                Layout.fillWidth: true
                spacing: 2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spacingSm

                    Dot { color: entry.value.success ? Theme.success : Theme.danger }
                    UiText {
                        Layout.fillWidth: true
                        text: entry.value.title
                    }
                    UiText {
                        text: entry.value.date
                        muted: true
                        font.pixelSize: Theme.fontSizeSmall
                        font.features: ({ tnum: 1 })
                    }
                }
                CopyRow {
                    Layout.leftMargin: -Theme.spacingSm
                    Layout.rightMargin: -Theme.spacingSm
                    text: entry.value.command
                }
                UiText {
                    Layout.fillWidth: true
                    text: entry.value.result
                    color: entry.value.success ? Theme.textMuted : Theme.warning
                    font.pixelSize: Theme.fontSizeSmall
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                }
            }
        }
    }
}
