pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "../components"
import "../theme"

// Taille des principaux propriétaires au fil des scans. La légende donne les valeurs du scan désigné,
// à la souris ou avec les flèches ; sinon, du dernier.
ColumnLayout {
    id: root

    property var chart: null
    property real plotHeight: 180
    readonly property var dates: chart?.dates ?? []
    // Rang du scan désigné.
    property int marked: -1
    readonly property int shown: marked >= 0 ? marked : dates.length - 1

    function point(series) {
        const at = dates[shown]?.[0];
        return series.points.find(point => point[0] === at) ?? null;
    }

    onChartChanged: {
        marked = -1;
        canvas.requestPaint();
    }

    spacing: Theme.spacingSm

    FocusScope {
        id: plot

        readonly property int gutter: 66
        readonly property real plotWidth: width - gutter - 8
        readonly property real plotHeight: height - 20

        Layout.fillWidth: true
        implicitHeight: root.plotHeight
        activeFocusOnTab: true
        Accessible.role: Accessible.Chart
        Accessible.name: qsTr("Évolution des principaux propriétaires")

        Keys.onLeftPressed: root.marked = Math.max(0, root.shown - 1)
        Keys.onRightPressed: root.marked = Math.min(root.dates.length - 1, root.shown + 1)

        function abscissa(value) {
            return gutter + value * plotWidth;
        }

        function ordinate(value) {
            return 10 + (1 - value) * plotHeight;
        }

        FocusRing { visible: plot.activeFocus }
        Repeater {
            model: root.chart?.scale ?? []

            Item {
                id: step
                required property int index
                required property string modelData

                y: plot.ordinate(index / 2)

                Rectangle {
                    x: plot.gutter
                    width: plot.plotWidth
                    height: 1
                    color: Theme.control
                }
                UiText {
                    x: plot.gutter - width - 10
                    y: -height / 2
                    text: step.modelData
                    muted: true
                    font.pixelSize: 11
                    font.features: ({ tnum: 1 })
                }
            }
        }
        Rectangle {
            visible: root.marked >= 0
            x: plot.abscissa(root.dates[root.marked]?.[0] ?? 0)
            y: 10
            width: 1
            height: plot.plotHeight
            color: Theme.dim
        }
        Canvas {
            id: canvas
            anchors.fill: parent
            renderTarget: Canvas.Image
            onWidthChanged: requestPaint()
            onPaint: {
                const context = getContext("2d");
                context.reset();
                context.lineWidth = 1.8;
                context.lineJoin = "round";
                for (const series of root.chart?.series ?? []) {
                    context.strokeStyle = String(Theme.tone(series.tone));
                    context.beginPath();
                    series.points.forEach(([x, y], index) => {
                        const step = index === 0 ? "moveTo" : "lineTo";
                        context[step](plot.abscissa(x), plot.ordinate(y));
                    });
                    context.stroke();
                }
            }
        }
        Repeater {
            model: root.marked >= 0 ? root.chart?.series ?? [] : []

            Rectangle {
                required property var modelData
                readonly property var point: root.point(modelData)

                visible: point !== null
                x: plot.abscissa(point?.[0] ?? 0) - 3
                y: plot.ordinate(point?.[1] ?? 0) - 3
                width: 7
                height: 7
                radius: 3.5
                color: Theme.tone(modelData.tone)
            }
        }
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            onExited: root.marked = -1
            onPositionChanged: mouse => {
                const gap = date => Math.abs(plot.abscissa(date[0]) - mouse.x);
                root.marked = root.dates.reduce((best, date, index) =>
                    gap(date) < gap(root.dates[best]) ? index : best, 0);
            }
        }
    }
    Flow {
        Layout.fillWidth: true
        spacing: Theme.spacingMd

        UiText {
            text: root.dates[root.shown]?.[1] ?? ""
            muted: true
            font.pixelSize: Theme.fontSizeSmall
            font.features: ({ tnum: 1 })
        }
        Repeater {
            model: root.chart?.series ?? []

            Row {
                id: legend
                required property var modelData

                spacing: 6

                Dot {
                    anchors.verticalCenter: parent.verticalCenter
                    color: Theme.tone(legend.modelData.tone)
                }
                UiText {
                    text: legend.modelData.name
                    secondary: true
                    font.pixelSize: Theme.fontSizeSmall
                }
                UiText {
                    text: root.point(legend.modelData)?.[2] ?? "–"
                    muted: true
                    font.pixelSize: Theme.fontSizeSmall
                    font.features: ({ tnum: 1 })
                }
            }
        }
    }
}
