import QtQuick
import QtQuick.Layouts
import "../services"

// Filtre de la vue affichée. Échap le vide, puis rend le clavier à la page.
InputField {
    id: root

    signal finished()

    Layout.maximumWidth: 220
    glyph: Glyphs.search
    placeholderText: qsTr("Filtrer")
    onTextChanged: Bridge.request("filter", { text: text })
    Keys.onEscapePressed: event => {
        event.accepted = text !== "" || activeFocus;
        if (text !== "") {
            clear();
        } else {
            finished();
        }
    }
    Keys.onReturnPressed: finished()
    Keys.onEnterPressed: finished()
}
