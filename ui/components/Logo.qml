import QtQuick
import "../theme"

// Même dessin que packaging/arch/hdg-disk.svg, dans un repère de 512, sans son cadre.
Canvas {
    id: root

    implicitWidth: 32
    implicitHeight: 32
    renderTarget: Canvas.Image
    Accessible.ignored: true

    onPaint: {
        const context = getContext("2d");
        const arc = (x, y, from, to, color) => {
            context.beginPath();
            context.strokeStyle = String(color);
            context.arc(x, y, 125, from * Math.PI / 180, to * Math.PI / 180);
            context.stroke();
        };
        context.reset();
        context.scale(width / 512, height / 512);
        context.lineWidth = 54;
        arc(256, 256, 8, 262, Theme.dim);
        // Secteur détaché : l'espace attribué à un programme.
        arc(277, 235, 270, 360, Theme.accent);
        context.beginPath();
        context.fillStyle = String(Theme.textPrimary);
        context.arc(256, 256, 30, 0, 2 * Math.PI);
        context.fill();
    }
}
