//@ pragma AppId hdg-disk
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import "components"
import "pages"
import "services"
import "theme"

// Fenêtre de hdg-disk. Le processus s'arrête quand elle se ferme : rien ne tourne en son absence.
ShellRoot {
    id: shell

    // Une suppression commencée va à son terme avant que la fenêtre, qui porte le pont, ne s'arrête.
    property bool leaving: false
    readonly property bool gone: leaving && !Bridge.frame.busy
    onGoneChanged: if (gone) Qt.quit()

    function quit() {
        leaving = true;
        window.visible = false;
    }

    FloatingWindow {
        id: window

        readonly property var views: [
            { name: "sources", title: qsTr("Sources") },
            { name: "programs", title: qsTr("Programmes") },
            { name: "tree", title: qsTr("Arborescence") },
            { name: "growth", title: qsTr("Croissance") },
            { name: "live", title: qsTr("En direct") },
            { name: "volumes", title: qsTr("Volumes") }
        ]
        readonly property string view: Bridge.frame.view
        readonly property bool asking: Bridge.cleanup !== null
        readonly property Item page: pages.children.find(loader => loader.shown === true)?.item ?? null

        title: "hdg-disk"
        implicitWidth: 1280
        implicitHeight: 800
        minimumSize: Qt.size(360, 400)
        color: Theme.canvas
        onClosed: shell.quit()

        // Échap : referme ce qui est au-dessus, puis la fenêtre.
        function leave() {
            if (asking) {
                Bridge.request("cancel-cleanup");
            } else if (Bridge.log !== null) {
                Bridge.request("journal", { on: false });
            } else if (!page?.back()) {
                shell.quit();
            }
        }

        Item {
            id: surface
            anchors.fill: parent

            Keys.onEscapePressed: window.leave()
            // Entrée active le bouton qui a le clavier, comme Espace.
            Keys.onReturnPressed: press()
            Keys.onEnterPressed: press()
            Keys.onPressed: event => {
                const control = event.modifiers & Qt.ControlModifier;
                if (control && (event.key === Qt.Key_W || event.key === Qt.Key_Q)) {
                    shell.quit();
                } else if (window.asking) {
                    return;
                } else if (event.key === Qt.Key_F5 || (control && event.key === Qt.Key_R)) {
                    target.scan();
                } else if (control && event.key === Qt.Key_L) {
                    target.edit();
                } else if ((control && event.key === Qt.Key_F) || event.key === Qt.Key_Slash) {
                    window.page?.edit();
                } else if (event.key === Qt.Key_J && !control) {
                    Bridge.request("journal", { on: Bridge.log === null });
                } else if (window.views[rank(event.text)]) {
                    Bridge.request("show", { view: window.views[rank(event.text)].name });
                } else {
                    return;
                }
                event.accepted = true;
            }

            // Rangée des chiffres, en QWERTY comme en AZERTY.
            function rank(text) {
                return text === "" ? -1 : Math.max("123456".indexOf(text), "&é\"'(-".indexOf(text));
            }

            function press() {
                const target = Window.activeFocusItem;
                if (target instanceof AbstractButton && target.enabled) {
                    target.click();
                }
            }

            RowLayout {
                anchors.fill: parent
                enabled: !window.asking
                spacing: 0

                Sidebar {
                    Layout.fillHeight: true
                    views: window.views
                    compact: window.width < 760
                }
                FocusScope {
                    id: content
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    focus: true

                    readonly property int margin: width > 620 ? Theme.spacingXl : Theme.spacingLg

                    ColumnLayout {
                        anchors.fill: parent
                        spacing: Theme.spacingSm

                        TargetBar {
                            id: target
                            Layout.fillWidth: true
                            Layout.topMargin: Theme.spacingLg
                            Layout.leftMargin: content.margin
                            Layout.rightMargin: content.margin
                            onFinished: pages.forceActiveFocus()
                        }
                        Banner {
                            Layout.leftMargin: content.margin
                            Layout.rightMargin: content.margin
                            text: Bridge.frame.error ?? ""
                            tint: Theme.danger
                            onDismissed: Bridge.request("dismiss", { notice: "error" })

                            IconButton {
                                glyph: Glyphs.copy
                                text: qsTr("Copier")
                                onClicked: Quickshell.clipboardText = Bridge.frame.error
                            }
                        }
                        Banner {
                            Layout.leftMargin: content.margin
                            Layout.rightMargin: content.margin
                            text: Bridge.frame.cleaned ?? ""
                            tint: Theme.success
                            onDismissed: Bridge.request("dismiss", { notice: "cleanup" })

                            IconButton {
                                glyph: Glyphs.scan
                                text: qsTr("Scanner à nouveau")
                                onClicked: {
                                    Bridge.request("dismiss", { notice: "cleanup" });
                                    Bridge.request("scan", {});
                                }
                            }
                        }
                        FocusScope {
                            id: pages
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            focus: true

                            View { name: "sources"; sourceComponent: SourcesPage {} }
                            View { name: "programs"; sourceComponent: ProgramsPage {} }
                            View { name: "tree"; sourceComponent: TreePage {} }
                            View { name: "growth"; sourceComponent: GrowthPage {} }
                            View { name: "live"; sourceComponent: LivePage {} }
                            View { name: "volumes"; sourceComponent: VolumesPage {} }
                        }
                    }

                    JournalPanel {
                        visible: Bridge.log !== null
                        onVisibleChanged: if (!visible) pages.forceActiveFocus()
                        anchors.right: parent.right
                        width: Math.min(parent.width, 380)
                        height: parent.height
                    }
                }
            }

            CleanupCard {
                onOpenChanged: if (!open) pages.forceActiveFocus()
            }
        }

        // Une page n'est construite qu'à sa première visite.
        component View: Loader {
            property string name: ""
            readonly property bool shown: window.view === name

            anchors.fill: parent
            active: false
            visible: shown
            enabled: shown
            focus: shown
            onShownChanged: show()
            onLoaded: show()
            Component.onCompleted: show()

            function show() {
                if (shown) {
                    active = true;
                    item?.forceActiveFocus();
                }
            }
        }

        // --- Présence à l'écran ----------------------------------------------------------------
        // Une fenêtre sur un autre bureau ne reçoit plus d'images du compositeur : sans image pendant
        // une seconde, les relevés « En direct » s'arrêtent. Les autres vues n'ont rien à arrêter.
        property bool seen: true
        onSeenChanged: Bridge.request("seen", { on: seen })

        Connections {
            target: surface.Window.window
            enabled: window.view === "live"
            function onFrameSwapped() {
                absence.stop();
                window.seen = true;
            }
        }
        Timer {
            interval: 2000
            running: window.view === "live" && window.seen
            repeat: true
            onTriggered: {
                surface.Window.window.update();
                absence.start();
            }
        }
        Timer {
            id: absence
            interval: 1000
            onTriggered: window.seen = window.view !== "live"
        }
    }

    // Commandes de `hdg-disk ui` et de `hdg-disk-gui`.
    IpcHandler {
        target: "window"

        // Refermer puis rouvrir ramène la fenêtre sur le bureau courant, au premier plan.
        function launch(start: string): void {
            shell.leaving = false;
            window.visible = false;
            window.visible = true;
            Bridge.request("launch", { start: start });
        }

        function toggle(): void {
            shell.quit();
        }
    }
}
