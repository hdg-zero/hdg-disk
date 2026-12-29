pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../theme"

// Mesures d'une page, envoyées par le pont : { label, value, tone }.
Flow {
    id: root

    property var facts: []
    property int size: Theme.fontSizeHeading

    Layout.fillWidth: true
    spacing: Theme.spacingLg

    Repeater {
        model: root.facts.length

        Column {
            id: item
            required property int index
            readonly property var fact: root.facts[index] ?? { label: "", value: "", tone: "" }

            spacing: 2

            UiText {
                text: item.fact.label
                muted: true
                font.pixelSize: Theme.fontSizeSmall
            }
            UiText {
                text: item.fact.value
                color: Theme.tone(item.fact.tone)
                font.pixelSize: root.size
                font.features: ({ tnum: 1 })
            }
        }
    }
}
