// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton
import QtQuick

/// All colours, sizes, and durations of the visual style. No other file has a colour literal.
///
/// A "skin" is an object for GlossRect: four gradient colours (top, end of the upper half, start of the lower half,
/// bottom), the colour of the outer border, and the colour of the inner light border.
QtObject {
    // Sizes
    readonly property int spacingSmall: 4
    readonly property int spacingMedium: 8
    readonly property int spacingLarge: 12
    readonly property int margin: 8
    readonly property int radiusSmall: 3
    readonly property int radiusMedium: 6
    readonly property int radiusPanel: 8
    readonly property int controlHeight: 26
    readonly property int rowHeight: 32
    readonly property int iconSmall: 16
    readonly property int iconMedium: 22
    readonly property int iconLarge: 32
    readonly property int sidebarWidth: 208
    readonly property int coverSmall: 40
    readonly property int coverCell: 176
    readonly property real fontSizeTitle: Qt.application.font.pointSize * 1.4

    // Durations in milliseconds
    readonly property int durationFast: 120
    readonly property int durationNormal: 220
    readonly property int durationSlow: 600

    // Text
    readonly property color text: "#14304d"
    readonly property color textMuted: "#4a6785"
    readonly property color textDisabled: "#8a9fb4"
    readonly property color textOnAccent: "#ffffff"
    readonly property color textShadow: "#a0ffffff"
    readonly property color textSelection: "#8fc4f0"
    readonly property color error: "#a3201a"
    readonly property color warning: "#7a5200"

    // Backdrop
    readonly property color skyTop: "#3f9fe6"
    readonly property color skyMiddle: "#9ad4f5"
    readonly property color skyBottom: "#d6f4e3"
    readonly property color bokehWhite: "#f2fbff"
    readonly property color bokehGreen: "#73e58f"
    readonly property color bokehCyan: "#4fdcf0"
    readonly property color bokehBlue: "#2f7fe0"
    readonly property color bubbleRim: "#58ffffff"
    readonly property color bubbleFill: "#12ffffff"

    // Glass panels
    readonly property color glassTop: "#a8ffffff"
    readonly property color glassBottom: "#5effffff"
    readonly property color glassBorder: "#8c2f628f"
    readonly property color glassInner: "#c8ffffff"
    readonly property color glassGlossTop: "#66ffffff"
    readonly property color glassGlossMiddle: "#1effffff"
    readonly property color glassGlossEnd: "#00ffffff"
    readonly property color barTop: "#b4eaf8ff"
    readonly property color barBottom: "#7ec8ee"
    readonly property color paneFill: "#c8ffffff"
    readonly property color paneFillBottom: "#a6ffffff"
    readonly property color cardTop: "#f2ffffff"
    readonly property color cardBottom: "#c8eaf8ff"
    readonly property color paneBorder: "#732f628f"
    readonly property color shadow: "#240d3354"
    readonly property color divider: "#4d2f628f"

    // Skins for GlossRect
    readonly property var skinButton: ({stops: ["#fcfdfe", "#eef1f4", "#dde3ea", "#c9d2dc"], border: "#6d7f92", inner: "#e6ffffff"})
    readonly property var skinButtonHover: ({stops: ["#f4fbff", "#d9f1fd", "#b6e5fb", "#8fd3f6"], border: "#2f7fb5", inner: "#d9ffffff"})
    readonly property var skinButtonDown: ({stops: ["#d6eefb", "#b4def4", "#7bc4ec", "#4eaee0"], border: "#235f8a", inner: "#66ffffff"})
    readonly property var skinButtonOff: ({stops: ["#f4f6f8", "#eceff2", "#e4e8ec", "#dde2e7"], border: "#aab6c2", inner: "#99ffffff"})
    readonly property var skinAccent: ({stops: ["#dff4ff", "#a9dcf8", "#6bbdee", "#2f95d8"], border: "#1f64a0", inner: "#99ffffff"})
    readonly property var skinAccentHover: ({stops: ["#eaf9ff", "#bfe9fc", "#83d2f6", "#41b0ec"], border: "#1f64a0", inner: "#b3ffffff"})
    readonly property var skinAccentDown: ({stops: ["#9ccdec", "#7fbbe3", "#4a9ed4", "#2578b8"], border: "#174d7c", inner: "#33ffffff"})
    readonly property var skinPlay: ({stops: ["#cdf6ff", "#6fd4f2", "#1c9bd8", "#2ac0b0"], border: "#145d92", inner: "#b3ffffff"})
    readonly property var skinPlayHover: ({stops: ["#dffaff", "#8fe0f8", "#35b0ea", "#45dcc0"], border: "#145d92", inner: "#ccffffff"})
    readonly property var skinPlayDown: ({stops: ["#7fc6e0", "#4ea9cf", "#1479b0", "#1c9a90"], border: "#0f456c", inner: "#4dffffff"})
    readonly property var skinRowHover: ({stops: ["#fbfdff", "#f1f7fe", "#e4effc", "#dae9fb"], border: "#b9d6f7", inner: "#99ffffff"})
    readonly property var skinRowSelected: ({stops: ["#eaf3fe", "#d7e8fc", "#c4dcf8", "#b5d2f4"], border: "#7da2ce", inner: "#b3ffffff"})
    readonly property var skinRowSelectedHover: ({stops: ["#e1eefd", "#c9e0fb", "#b2d3f6", "#a2c7f1"], border: "#6e96c6", inner: "#b3ffffff"})
    readonly property var skinRowInactive: ({stops: ["#f7f9fb", "#eef1f4", "#e4e8ec", "#dbe0e5"], border: "#c5cdd6", inner: "#99ffffff"})
    readonly property var skinTabSelected: ({stops: ["#ffffff", "#f6fbff", "#e6f3fc", "#d6eaf9"], border: "#5d86ad", inner: "#ccffffff"})
    readonly property var skinTabHover: ({stops: ["#f4fbff", "#e2f4fd", "#cfeafb", "#bfe0f6"], border: "#7fb0d6", inner: "#99ffffff"})
    readonly property var skinTab: ({stops: ["#66ffffff", "#4dffffff", "#33ffffff", "#26ffffff"], border: "#8c2f628f", inner: "#4dffffff"})
    readonly property var skinMessageWarning: ({stops: ["#fff8dc", "#fff0b5", "#ffe88c", "#ffe073"], border: "#b58a1c", inner: "#99ffffff"})
    readonly property var skinMessageError: ({stops: ["#ffe9e6", "#ffd3cd", "#ffbfb6", "#ffada2"], border: "#b0382c", inner: "#99ffffff"})

    // Fields
    readonly property color fieldFill: "#fcfeff"
    readonly property color fieldFillOff: "#cceef3f8"
    readonly property color fieldBorder: "#8697aa"
    readonly property color fieldBorderHover: "#4f8fc0"
    readonly property color fieldBorderFocus: "#2f7fb5"
    readonly property color fieldGlow: "#664fb0f0"
    readonly property color fieldShade: "#26000000"

    // Sliders and progress bars
    readonly property color grooveTop: "#8aa0b6"
    readonly property color grooveBottom: "#dbe7f1"
    readonly property color grooveBorder: "#5f7b96"
    readonly property var fillStops: ["#d4f9a8", "#a2e868", "#62c92c", "#8de04c"]
    readonly property color fillBorder: "#3a8a1c"
    readonly property color handleTop: "#ffffff"
    readonly property color handleBottom: "#c4dcf2"
    readonly property color handleBorder: "#4b6f94"
    readonly property color handleBorderHover: "#2f7fb5"

    // Scroll bar
    readonly property color scrollTrack: "#40ffffff"
    readonly property color scrollTrackBorder: "#592f628f"

    // Tool tip and dialog
    readonly property color tipTop: "#fdfeff"
    readonly property color tipBottom: "#dcebf8"
    readonly property color tipBorder: "#5f7f9f"
    readonly property color dim: "#55103050"

    // Cover art
    readonly property color coverFrame: "#f2ffffff"
    readonly property color coverBorder: "#733c6a92"
    readonly property color coverEmptyTop: "#cdeefc"
    readonly property color coverEmptyBottom: "#8fd1ee"
    readonly property color coverGloss: "#40ffffff"

    // Busy indicator
    readonly property color busyDot: "#2f95d8"
}
