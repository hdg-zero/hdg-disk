import QtQuick
import QtQuick.Controls.Basic
import "../services"
import "../theme"

// Longue liste, dont le pont n'envoie que les lignes visibles : `model` en donne le nombre, `rows` en
// décrit quelques-unes à partir de `first`.
ListView {
    id: root

    property var rows: []
    property int first: 0
    readonly property int margin: 20
    property string asked: ""

    // Ligne désignée au clavier.
    signal moved(int index)

    function row(index) {
        return rows[index - first] ?? null;
    }

    // Demande ce qui est à l'écran, avec un peu d'avance.
    function ask() {
        if (!visible || count === 0) {
            return;
        }
        const top = Math.max(0, indexAt(1, contentY + 1));
        const visibleRows = Math.ceil(height / 28);
        const from = Math.max(0, top - margin);
        if (Math.abs(from - first) < margin / 2 && first + rows.length >= Math.min(count, top + visibleRows + 1)
                && first <= top) {
            return;
        }
        const key = from + "/" + visibleRows + "/" + count;
        if (key !== asked) {
            asked = key;
            Bridge.request("rows", { first: from, count: visibleRows + 2 * margin });
        }
    }

    // Le clavier est dans l'en-tête, qui défile avec la liste.
    readonly property bool above: headerItem?.activeFocus ?? false
    // Qt donne le clavier à la ligne désignée chaque fois que la liste change. Le filtre et les pastilles
    // doivent le garder : seul `take` le leur retire.
    property bool taking: false
    onAboveChanged: if (!above && activeFocus && !taking) Qt.callLater(rise)

    // Donne le clavier à la ligne désignée.
    function take() {
        taking = true;
        (currentItem ?? root).forceActiveFocus(Qt.OtherFocusReason);
        taking = false;
    }

    // Donne le clavier à l'en-tête. Qt le saute en revenant des lignes par Maj+Tab : elles l'appellent.
    function rise() {
        headerItem?.forceActiveFocus(Qt.TabFocusReason);
    }

    function go(index) {
        currentIndex = Math.max(0, Math.min(count - 1, index));
        if (currentIndex === 0) {
            positionViewAtBeginning();
        }
        moved(currentIndex);
    }

    activeFocusOnTab: true
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    highlightMoveDuration: 0
    highlightResizeDuration: 0
    cacheBuffer: 0
    reuseItems: true
    Accessible.role: Accessible.List

    onRowsChanged: asked = ""
    onContentYChanged: Qt.callLater(ask)
    onHeightChanged: Qt.callLater(ask)
    onCountChanged: Qt.callLater(ask)
    onVisibleChanged: Qt.callLater(ask)

    Keys.onUpPressed: event => {
        if (above) {
            event.accepted = false;
        } else if (currentIndex > 0) {
            go(currentIndex - 1);
        } else {
            rise();
        }
    }
    Keys.onDownPressed: event => {
        if (above) {
            take();
        } else {
            go(currentIndex + 1);
        }
    }
    Keys.onPressed: event => {
        const page = Math.max(1, Math.floor(height / 28) - 1);
        const target = {
            [Qt.Key_Home]: 0, [Qt.Key_End]: count - 1,
            [Qt.Key_PageUp]: currentIndex - page, [Qt.Key_PageDown]: currentIndex + page
        }[event.key];
        if (target !== undefined && !above) {
            go(target);
            event.accepted = true;
        }
    }

    ScrollBar.vertical: ScrollBar {
        id: bar
        width: 7
        contentItem: Rectangle {
            radius: 3
            color: Theme.controlHover
            visible: bar.size < 1
        }
    }
}
