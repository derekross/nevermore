pragma Singleton
import QtQuick
import QtCore
import app.nevermore

// Every component reads colours, type, shape and chrome style from here and
// never hard-codes them, so each screen works in all three skins.
QtObject {
    id: skin

    // "gothic" | "neon" | "omarchy". The Omarchy skin is only offered when
    // Omarchy's theme files exist; otherwise it falls back to Gothic.
    property string name: prefs.skin
    readonly property bool omarchyAvailable: OmarchyTheme.available
    readonly property string active: (name === "omarchy" && !omarchyAvailable) ? "gothic" : name
    readonly property var available: omarchyAvailable ? ["gothic", "neon", "omarchy"] : ["gothic", "neon"]

    function use(skinName) {
        if (available.indexOf(skinName) >= 0)
            prefs.skin = skinName
    }
    function cycle() {
        const i = available.indexOf(active)
        use(available[(i + 1) % available.length])
    }

    property Settings prefs: Settings {
        category: "appearance"
        property string skin: "gothic"
        // Accent overrides per skin ("" = the skin's own; Omarchy's follows
        // the system theme unless set).
        property string accentGothic: ""
        property string accentNeon: ""
        property string accentOmarchy: ""
        // Interface size (1 = normal). Read at startup, before Qt starts
        // (ui_scale.rs), so a change applies after a restart. Never synced:
        // each computer keeps its own.
        property real uiScale: 1.0
    }

    /// This skin's accent override, or "".
    readonly property string accentOverride: active === "neon" ? prefs.accentNeon
        : active === "omarchy" ? prefs.accentOmarchy : prefs.accentGothic
    function setAccent(color) {
        const c = /^#[0-9a-fA-F]{6}$/.test(color || "") ? color : ""
        if (active === "neon") prefs.accentNeon = c
        else if (active === "omarchy") prefs.accentOmarchy = c
        else prefs.accentGothic = c
    }
    function luminance(c) {
        const f = (v) => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)
        return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    // Bundled OFL fonts (licences in assets/fonts).
    property FontLoader fellRegular: FontLoader { source: "qrc:/nevermore/fonts/IMFellDWPica-Regular.ttf" }
    property FontLoader fellItalic: FontLoader { source: "qrc:/nevermore/fonts/IMFellDWPica-Italic.ttf" }
    property FontLoader spectral: FontLoader { source: "qrc:/nevermore/fonts/Spectral-Regular.ttf" }
    property FontLoader spectralItalic: FontLoader { source: "qrc:/nevermore/fonts/Spectral-Italic.ttf" }
    property FontLoader spectralMedium: FontLoader { source: "qrc:/nevermore/fonts/Spectral-Medium.ttf" }
    property FontLoader spectralSemi: FontLoader { source: "qrc:/nevermore/fonts/Spectral-SemiBold.ttf" }
    property FontLoader unbounded: FontLoader { source: "qrc:/nevermore/fonts/Unbounded-Variable.ttf" }
    property FontLoader manrope: FontLoader { source: "qrc:/nevermore/fonts/Manrope-Variable.ttf" }
    property FontLoader plex: FontLoader { source: "qrc:/nevermore/fonts/IBMPlexSans-Variable.ttf" }

    readonly property var gothic: ({
        bg: "#08070b", surface: "#08070b", surfaceRaised: "#1a1424", inset: "#050407",
        rail: "#050407", line: "#241d2e", lineActive: "#241d2e",
        text: "#ece6f3", textMuted: "#a89eb6", link: "#b48cff",
        accent: "#9a5cff", onAccent: "#08070b",
        danger: "#e0566b", dangerText: "#ffb3bf", dangerSurface: "#1f0d13",
        warn: "#f0b35a", live: "#d6c2ff",
        display: fellRegular.name || "serif", body: spectral.name || "serif", mono: spectral.name || "serif",
        titleSize: 30, titleWeight: Font.Normal, bodySize: 14,
        radius: 0, pill: 0, avatarRound: true, borderWidth: 1, gap: 0,
        glow: false, chrome: "rail"
    })

    readonly property var neon: ({
        bg: "#040308", surface: Qt.rgba(1, 1, 1, 0.045), surfaceRaised: Qt.rgba(1, 1, 1, 0.07), inset: Qt.rgba(1, 1, 1, 0.05),
        rail: Qt.rgba(1, 1, 1, 0.05), line: Qt.rgba(1, 1, 1, 0.10), lineActive: Qt.rgba(0.75, 0.6, 1, 0.45),
        text: "#efeaf7", textMuted: "#bcb3cc", link: "#d4b8ff",
        accent: "#8e44ff", onAccent: "#ffffff",
        danger: "#ff7891", dangerText: "#ffc0cb", dangerSurface: Qt.rgba(1, 0.35, 0.47, 0.12),
        warn: "#ffc46b", live: "#e3cfff",
        display: unbounded.name || "sans-serif", body: manrope.name || "sans-serif", mono: manrope.name || "sans-serif",
        titleSize: 20, titleWeight: Font.Bold, bodySize: 14,
        radius: 22, pill: 999, avatarRound: true, borderWidth: 1, gap: 14,
        glow: true, chrome: "floatingRail"
    })

    // Live from Omarchy; anything the theme doesn't define falls back to Gothic.
    function pick(value, fallback) { return value && value.length > 0 ? value : fallback }
    readonly property var omarchy: ({
        bg: pick(OmarchyTheme.darkerBackground, gothic.bg),
        surface: pick(OmarchyTheme.background, gothic.surface),
        surfaceRaised: pick(OmarchyTheme.lighterBackground, gothic.surfaceRaised),
        inset: pick(OmarchyTheme.darkBackground, gothic.inset),
        rail: pick(OmarchyTheme.darkerBackground, gothic.rail),
        line: pick(OmarchyTheme.muted, gothic.line),
        lineActive: pick(OmarchyTheme.activeBorder, pick(OmarchyTheme.accent, gothic.accent)),
        text: pick(OmarchyTheme.brightForeground, pick(OmarchyTheme.foreground, gothic.text)),
        textMuted: pick(OmarchyTheme.foreground, gothic.textMuted),
        link: pick(OmarchyTheme.accent, gothic.link),
        accent: pick(OmarchyTheme.accent, gothic.accent),
        onAccent: pick(OmarchyTheme.darkerBackground, "#000000"),
        danger: pick(OmarchyTheme.red, gothic.danger),
        dangerText: pick(OmarchyTheme.red, gothic.dangerText),
        dangerSurface: pick(OmarchyTheme.darkBackground, gothic.dangerSurface),
        warn: pick(OmarchyTheme.yellow, gothic.warn),
        live: pick(OmarchyTheme.green, gothic.live),
        display: pick(OmarchyTheme.monoFamily, "monospace"),
        body: plex.name || "sans-serif",
        mono: pick(OmarchyTheme.monoFamily, "monospace"),
        titleSize: OmarchyTheme.fontBaseSize + 2, titleWeight: Font.DemiBold,
        bodySize: OmarchyTheme.fontBaseSize + 2,
        radius: 0, pill: 0, avatarRound: false, borderWidth: 2, gap: 8,
        glow: false, chrome: "workspaceBar"
    })

    readonly property var t: active === "neon" ? neon : (active === "omarchy" ? omarchy : gothic)

    // Flat aliases so components can write Skin.text instead of Skin.t.text.
    readonly property color bg: t.bg
    readonly property color surface: t.surface
    readonly property color surfaceRaised: t.surfaceRaised
    readonly property color inset: t.inset
    readonly property color rail: t.rail
    readonly property color line: t.line
    readonly property color lineActive: t.lineActive
    readonly property color text: t.text
    readonly property color textMuted: t.textMuted
    readonly property color accent: accentOverride.length > 0 ? accentOverride : t.accent
    readonly property color link: accentOverride.length > 0 ? Qt.lighter(accentOverride, 1.35) : t.link
    // Text on the accent: whichever of black or white reads better.
    readonly property color onAccent: accentOverride.length > 0 ? (luminance(accent) > 0.25 ? "#08070b" : "#ffffff") : t.onAccent
    readonly property color danger: t.danger
    readonly property color dangerText: t.dangerText
    readonly property color dangerSurface: t.dangerSurface
    readonly property color warn: t.warn
    readonly property color live: t.live
    readonly property string displayFont: t.display
    readonly property string bodyFont: t.body
    readonly property string monoFont: t.mono
    readonly property int titleSize: t.titleSize
    readonly property int titleWeight: t.titleWeight
    readonly property int bodySize: t.bodySize
    readonly property int radius: t.radius
    readonly property int pill: t.pill
    readonly property bool avatarRound: t.avatarRound
    readonly property int borderWidth: t.borderWidth
    readonly property int gap: t.gap
    readonly property bool glow: t.glow
    readonly property string chrome: t.chrome
}
