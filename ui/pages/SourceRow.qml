pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Une source, son explication une fois dépliée, et ses éléments.
ColumnLayout {
    id: root

    property var source: ({ id: "", name: "", tone: "", size: "", ratio: 0, share: "", cleanable: false, opened: null })
    property int scan: 0
    readonly property var opened: source.opened
    readonly property bool compact: width < 520

    function clean() {
        if (source.cleanable) {
            Bridge.request("clean-source", { source: source.id });
        }
    }

    Layout.fillWidth: true
    spacing: 0

    AbstractButton {
        id: line

        readonly property bool navigable: true

        Layout.fillWidth: true
        Layout.leftMargin: -Theme.spacingSm
        Layout.rightMargin: -Theme.spacingSm
        implicitHeight: 40
        leftPadding: Theme.spacingSm
        rightPadding: Theme.spacingXs
        focusPolicy: Qt.StrongFocus
        hoverEnabled: true
        Accessible.name: root.source.name + ", " + root.source.size
        Accessible.checkable: true
        Accessible.checked: root.opened !== null
        onClicked: Bridge.request("expand", { source: root.source.id })
        Keys.onDeletePressed: root.clean()
        Keys.onRightPressed: if (root.opened === null) click()
        Keys.onLeftPressed: if (root.opened !== null) click()

        background: Rectangle {
            radius: Theme.radius
            color: line.hovered || root.opened !== null ? Theme.surface : "transparent"

            FocusRing { visible: line.visualFocus }
        }
        contentItem: RowLayout {
            spacing: 10

            Glyph {
                size: 13
                text: root.opened !== null ? Glyphs.expand : Glyphs.next
                color: Theme.textMuted
            }
            Dot { color: Theme.tone(root.source.tone) }
            UiText {
                Layout.fillWidth: true
                text: root.source.name
                font.pixelSize: Theme.fontSizeName
            }
            Gauge {
                visible: !root.compact
                // La jauge prend la place que le nom laisse : elle relie les deux bouts d'une ligne large.
                implicitWidth: Math.max(60, root.width * 0.55 - 300)
                ratio: root.source.ratio
            }
            UiText {
                visible: !root.compact
                Layout.preferredWidth: 38
                horizontalAlignment: Text.AlignRight
                text: root.source.share
                muted: true
                font.pixelSize: Theme.fontSizeSmall
                font.features: ({ tnum: 1 })
            }
            UiText {
                Layout.preferredWidth: root.compact ? implicitWidth : 78
                horizontalAlignment: Text.AlignRight
                text: root.source.size
                font.features: ({ tnum: 1 })
            }
            Cleaner {
                compact: root.compact
                shown: root.source.cleanable
                onClicked: root.clean()
            }
        }
    }

    ColumnLayout {
        visible: root.opened !== null
        Layout.fillWidth: true
        Layout.leftMargin: root.compact ? Theme.spacingSm : 46
        Layout.topMargin: Theme.spacingSm
        Layout.bottomMargin: Theme.spacingMd
        spacing: Theme.spacingSm

        Repeater {
            model: root.opened === null ? [] : [root.opened.about, root.opened.impact]

            UiText {
                required property string modelData

                Layout.fillWidth: true
                text: modelData
                secondary: true
                wrapMode: Text.Wrap
                lineHeight: 1.15
            }
        }
        Facts {
            size: Theme.fontSizeBody
            facts: root.opened === null ? [] : [
                { label: qsTr("Suppression"), value: root.opened.safety[0], tone: root.opened.safety[1] },
                { label: qsTr("Programme"), value: root.opened.program, tone: "secondary" },
                ...root.opened.apparent === null ? []
                    : [{ label: qsTr("Apparent"), value: root.opened.apparent, tone: "secondary" }]
            ]
        }
        UiText {
            visible: text !== ""
            Layout.fillWidth: true
            text: root.opened?.notes ?? ""
            muted: true
            font.pixelSize: Theme.fontSizeSmall
            wrapMode: Text.Wrap
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Repeater {
                model: root.opened?.items.length ?? 0

                Control {
                    id: item

                    required property int index
                    readonly property var value: root.opened?.items[index] ?? { label: "", path: "", size: "", cleanable: false }
                    readonly property bool navigable: true

                    function clean() {
                        if (value.cleanable) {
                            Bridge.request("clean-item", { source: root.source.id, item: index, scan: root.scan });
                        }
                    }

                    Layout.fillWidth: true
                    Layout.leftMargin: -Theme.spacingSm
                    implicitHeight: 30
                    leftPadding: Theme.spacingSm
                    rightPadding: 0
                    focusPolicy: Qt.StrongFocus
                    hoverEnabled: true
                    Accessible.name: value.label + ", " + value.size
                    Keys.onDeletePressed: clean()

                    Tip {
                        visible: (item.hovered || item.visualFocus) && text !== ""
                        text: item.value.path
                    }

                    background: Rectangle {
                        radius: Theme.radius
                        color: item.hovered ? Theme.surface : "transparent"

                        FocusRing { visible: item.visualFocus }
                    }
                    contentItem: RowLayout {
                        spacing: 10

                        UiText {
                            Layout.fillWidth: true
                            text: item.value.label
                            secondary: true
                        }
                        UiText {
                            text: item.value.size
                            secondary: true
                            font.features: ({ tnum: 1 })
                        }
                        Cleaner {
                            compact: root.compact
                            shown: item.value.cleanable
                            onClicked: item.clean()
                        }
                    }
                }
            }
        }
        UiText {
            visible: (root.opened?.hidden ?? 0) > 0
            text: qsTr("et %1 autres").arg(root.opened?.hidden)
            muted: true
            font.pixelSize: Theme.fontSizeSmall
        }
    }

    // Occupe sa place même sans nettoyage possible : les tailles restent alignées.
    component Cleaner: ActionButton {
        property bool compact: false
        property bool shown: true

        quiet: true
        enabled: shown
        opacity: shown ? 1 : 0
        leftPadding: compact ? 7 : 13
        rightPadding: leftPadding
        implicitWidth: compact ? 30 : 92
        glyph: compact ? Glyphs.clean : ""
        text: compact ? "" : qsTr("Nettoyer")
        Accessible.name: qsTr("Nettoyer")
    }
}
