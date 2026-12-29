import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "../theme"

// Colonne défilante. L'élément qui reçoit le clavier reste toujours visible, et les flèches passent
// d'une ligne à l'autre : une ligne est un élément dont `navigable` est vrai.
Flickable {
    id: root

    // Les flèches font défiler une page qui n'a rien à choisir.
    property bool scrolls: false
    default property alias content: column.data
    readonly property Item focused: Window.activeFocusItem
    // Au-delà, l'œil perd le lien entre les deux bouts d'une ligne.
    property int maximumWidth: 1100
    readonly property int columnWidth: Math.min(width - 2 * margin, maximumWidth)
    readonly property int margin: width > 620 ? Theme.spacingXl : Theme.spacingLg

    contentHeight: column.implicitHeight + Theme.spacingSm + margin
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    onFocusedChanged: {
        if (contains(column, focused)) {
            reveal(focused);
        } else {
            Qt.callLater(recover);
        }
    }
    onEnabledChanged: Qt.callLater(recover)

    function contains(ancestor, item) {
        for (let parent = item; parent; parent = parent.parent) {
            if (parent === ancestor) {
                return true;
            }
        }
        return false;
    }

    // La ligne qui avait le clavier a disparu : la page le reprend.
    function recover() {
        if (enabled && visible && !activeFocus && (!focused || contains(focused, root))) {
            forceActiveFocus();
        }
    }

    function reveal(item) {
        const top = item.mapToItem(contentItem, 0, 0).y - margin;
        const bottom = top + item.height + 2 * margin;
        const limit = Math.max(0, contentHeight - height);
        if (top < contentY) {
            contentY = Math.max(0, top);
        } else if (bottom > contentY + height) {
            contentY = Math.min(limit, bottom - height);
        }
    }

    function lines(item) {
        if (!item.visible) {
            return [];
        }
        if (item.navigable === true) {
            return [item];
        }
        return Array.from(item.children).reduce((found, child) => found.concat(lines(child)), []);
    }

    function scroll(delta) {
        contentY = Math.max(0, Math.min(contentHeight - height, contentY + delta));
    }

    function step(delta) {
        const found = scrolls ? [] : lines(column);
        if (found.length === 0) {
            scroll(delta * 60);
            return;
        }
        const index = found.indexOf(focused);
        const next = index < 0 ? (delta > 0 ? 0 : found.length - 1) : index + delta;
        found[next]?.forceActiveFocus(Qt.TabFocusReason);
    }

    // Qt passe d'une zone défilante à ce qui la suit, sans entrer dedans.
    Keys.onTabPressed: event => {
        const next = focused === root ? column.nextItemInFocusChain(true) : null;
        event.accepted = next !== null && contains(column, next);
        if (event.accepted) {
            next.forceActiveFocus(Qt.TabFocusReason);
        }
    }
    Keys.onDownPressed: step(1)
    Keys.onUpPressed: step(-1)
    Keys.onPressed: event => {
        if (event.key === Qt.Key_PageDown || event.key === Qt.Key_PageUp) {
            scroll((event.key === Qt.Key_PageDown ? 1 : -1) * (height - 40));
            event.accepted = true;
            return;
        }
        const found = event.key === Qt.Key_Home || event.key === Qt.Key_End ? lines(column) : [];
        if (found.length > 0) {
            found[event.key === Qt.Key_Home ? 0 : found.length - 1].forceActiveFocus(Qt.TabFocusReason);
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

    ColumnLayout {
        id: column
        width: root.columnWidth
        x: root.margin
        y: Theme.spacingSm
        spacing: Theme.spacingLg
    }
}
