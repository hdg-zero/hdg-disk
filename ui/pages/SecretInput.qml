import QtQuick
import QtQuick.Layouts
import "../components"
import "../services"
import "../theme"

// Phrase secrète. QML ne sait pas effacer une chaîne : elle n'est donc jamais entière ici. Chaque
// frappe part aussitôt vers le pont, qui la garde et l'efface ; la fenêtre n'en connaît que la longueur.
FocusScope {
    id: root

    property int length: 0

    function submit() {
        Bridge.request("submit-secret");
    }

    implicitHeight: 44

    RowLayout {
        anchors.fill: parent
        anchors.bottomMargin: 12
        spacing: Theme.spacingSm

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredWidth: 280
            Layout.maximumWidth: 280
            implicitHeight: 32
            radius: Theme.radius
            color: Theme.control
            border.width: key.activeFocus ? 1 : 0
            border.color: Theme.accent
            clip: true

            // Garde le caractère le temps de le transmettre. Un vrai champ est nécessaire pour les
            // touches mortes et le collage.
            TextInput {
                id: key
                anchors.fill: parent
                focus: true
                opacity: 0
                inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                Accessible.role: Accessible.EditableText
                Accessible.passwordEdit: true
                Accessible.name: qsTr("Phrase secrète")
                onTextEdited: {
                    if (text !== "") {
                        Bridge.type(text);
                        text = "";
                    }
                }
                Keys.onReturnPressed: root.submit()
                Keys.onEnterPressed: root.submit()
                Keys.onEscapePressed: Bridge.request("cancel-unlock")
                Keys.onPressed: event => {
                    if (event.key === Qt.Key_Backspace) {
                        Bridge.request("erase", { all: (event.modifiers & Qt.ControlModifier) !== 0 });
                        event.accepted = true;
                    }
                }
            }
            UiText {
                visible: root.length === 0
                anchors.verticalCenter: parent.verticalCenter
                x: 10
                text: qsTr("Phrase secrète")
                muted: true
            }
            Row {
                x: Math.min(10, parent.width - width - 10)
                height: parent.height
                spacing: 5

                Repeater {
                    model: root.length

                    Dot {
                        anchors.verticalCenter: parent?.verticalCenter
                        implicitWidth: 6
                        implicitHeight: 6
                        color: Theme.textPrimary
                    }
                }
            }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.IBeamCursor
                onClicked: key.forceActiveFocus()
            }
        }
        ActionButton {
            primary: true
            enabled: root.length > 0
            text: qsTr("Valider")
            onClicked: root.submit()
        }
        ActionButton {
            quiet: true
            text: qsTr("Annuler")
            onClicked: Bridge.request("cancel-unlock")
        }
        Item { Layout.fillWidth: true }
    }
}
