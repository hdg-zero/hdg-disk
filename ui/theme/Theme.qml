pragma Singleton
import QtQuick
import Quickshell

// Fond noir pur, sans contour : l'espacement et la typographie portent la hiérarchie. Un aplat
// signale ce qui se touche, l'accent un état. Aucune couleur n'est écrite ailleurs.
Singleton {
    // --- Fonds -------------------------------------------------------------------------
    readonly property color canvas: "#000000"
    // Ligne survolée, dialogue, message.
    readonly property color surface: "#0c1013"
    // Bouton, champ, interrupteur.
    readonly property color control: "#181d22"
    readonly property color controlHover: "#242b31"
    readonly property color scrim: Qt.rgba(0, 0, 0, 0.72)

    // --- Texte -------------------------------------------------------------------------
    readonly property color textPrimary: "#eef1f4"
    readonly property color textSecondary: "#9aa6b0"
    readonly property color textMuted: "#788691"
    // Tracé d'arrière-plan : ne porte aucune information.
    readonly property color dim: "#3c464f"

    // --- Accent et états ---------------------------------------------------------------
    readonly property color accent: "#9fb6c6"
    readonly property color accentHover: "#b8cbd8"
    readonly property color accentInk: "#0a0e11"
    readonly property color danger: "#e8928c"
    readonly property color warning: "#e2bd8f"
    readonly property color success: "#9fcbb0"

    // Catégories, couches et courbes.
    readonly property color sky: "#86b0db"
    readonly property color lilac: "#b4a6d6"
    readonly property color teal: "#86c4c0"
    readonly property color copper: "#d6a486"
    readonly property color rose: "#d698b2"

    // Couleurs désignées par nom dans l'état que publie le pont.
    readonly property var tones: ({
        primary: textPrimary, secondary: textSecondary, muted: textMuted,
        accent: accent, good: success, warning: warning, danger: danger,
        sky: sky, lilac: lilac, teal: teal, copper: copper, rose: rose
    })

    // Treemap : une teinte par propriétaire, les mêmes plus sombres pour les fichiers, puis le reste.
    readonly property var tints: {
        const folders = ["#2d3943", "#3f3630", "#2d3b35", "#373342", "#3d382c", "#2b3a3c", "#3e3137", "#2e3546"];
        return [...folders, ...folders.map(tint => String(Qt.darker(tint, 1.43))), "#1c2126"];
    }

    function tone(name) {
        return tones[name] ?? textSecondary;
    }

    // --- Typographie -------------------------------------------------------------------
    readonly property string fontFamily: "Inter"
    readonly property string monoFontFamily: "JetBrainsMono Nerd Font"
    readonly property int fontSizeSmall: 12
    readonly property int fontSizeBody: 13
    readonly property int fontSizeName: 14
    readonly property int fontSizeHeading: 16
    readonly property int fontSizeTitle: 22

    // --- Espacements -------------------------------------------------------------------
    readonly property int spacingXs: 4
    readonly property int spacingSm: 8
    readonly property int spacingMd: 14
    readonly property int spacingLg: 20
    readonly property int spacingXl: 32

    readonly property real radius: 9
    readonly property real radiusModal: 14

    readonly property int animDuration: 120
}
