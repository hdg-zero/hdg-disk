pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../theme"

// Répartition d'un total ; sa légende sert de filtre.
ColumnLayout {
    id: root

    property var shares: []
    property var current: null
    property string everything: ""
    property string total: ""
    // Part montrée, mais qui ne se filtre pas.
    property string fixed: ""

    signal picked(var id)

    Layout.fillWidth: true
    spacing: Theme.spacingSm

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 8
        radius: 4
        color: Theme.control
        clip: true

        Row {
            anchors.fill: parent

            Repeater {
                model: root.shares.length

                Rectangle {
                    required property int index
                    readonly property var share: root.shares[index] ?? { id: "", ratio: 0, tone: "" }

                    width: share.ratio * root.width
                    height: 8
                    opacity: root.current === null || root.current === share.id ? 1 : 0.3
                    color: Theme.tone(share.tone)
                }
            }
        }
    }
    Flow {
        Layout.fillWidth: true
        Layout.leftMargin: -9
        spacing: 2

        Chip {
            text: root.everything
            detail: root.total
            current: root.current === null
            onClicked: root.picked(null)
        }
        Repeater {
            model: root.shares.length

            Chip {
                required property int index
                readonly property var share: root.shares[index] ?? { id: "", label: "", size: "", tone: "" }

                enabled: share.id !== root.fixed
                text: share.label
                detail: share.size
                tint: Theme.tone(share.tone)
                current: root.current === share.id
                onClicked: root.picked(current ? null : share.id)
            }
        }
    }
}
