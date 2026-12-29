import QtQuick
import QtQuick.Layouts
import "../services"

// Filtre de la vue affichée. Échap le vide, puis rend le clavier à la page.
InputField {
    id: root

    signal finished()

    // Part de la fenêtre que prend le champ dans une page large.
    property real room: 0

    Layout.maximumWidth: Math.max(220, room * 0.25)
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
