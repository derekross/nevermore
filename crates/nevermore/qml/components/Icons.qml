pragma Singleton
import QtQuick

// Stroke icon paths on a 24×24 grid.
QtObject {
    readonly property string compose: "M4 20l4-1 11-11-3-3L5 16z"
    readonly property string decks: "M3 4h5v16H3zM10 4h5v16h-5zM17 4h4v16h-4z"
    readonly property string messages: "M4 5h16v11H9l-5 4z"
    readonly property string bell: "M6 16 V11 a6 6 0 0 1 12 0 v5 l2 2 H4 zM10 20 h4"
    readonly property string sparkle: "M12 3l2 5 5 2-5 2-2 5-2-5-5-2 5-2z"
    readonly property string photo: "M3 5 h18 v14 H3 zM3 16 l5 -5 4 4 3 -3 6 6 M15 8.5 a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0 -3 0"
    readonly property string smile: "M3 12 a9 9 0 1 0 18 0 9 9 0 1 0 -18 0 M8 14 c1.5 2.2 6.5 2.2 8 0 M9 9 v1 M15 9 v1"
    readonly property string warning: "M12 3l10 18H2zM12 10v4M12 17v.5"
    // Pickaxe (Lucide, ISC).
    readonly property string pickaxe: "M14.531 12.469 6.619 20.38 a1 1 0 1 1 -3 -3 l7.912 -7.912 M15.686 4.314 A12.5 12.5 0 0 0 5.461 2.958 1 1 0 0 0 5.58 4.71 a22 22 0 0 1 6.318 3.393 M17.7 3.7 a1 1 0 0 0 -1.4 0 l-4.6 4.6 a1 1 0 0 0 0 1.4 l2.6 2.6 a1 1 0 0 0 1.4 0 l4.6 -4.6 a1 1 0 0 0 0 -1.4 zM19.686 8.314 a12.501 12.501 0 0 1 1.356 10.225 1 1 0 0 1 -1.751 -.119 22 22 0 0 0 -3.393 -6.319"
    readonly property string stop: "M7 7h10v10H7z"
    readonly property string play: "M8 5l11 7-11 7z"
    readonly property string pause: "M8 5v14M16 5v14"
    readonly property string redo: "M4 12 a8 8 0 1 0 2.5 -5.8 M4 4 v4 h4"
    readonly property string mic: "M9 4 h6 v9 a3 3 0 0 1 -6 0 zM5 12 a7 7 0 0 0 14 0 M12 19 v2"
    // Gear (Feather icons, MIT).
    readonly property string settings: "M12 15 a3 3 0 1 0 0 -6 3 3 0 0 0 0 6 zM19.4 15 a1.65 1.65 0 0 0 .33 1.82 l.06 .06 a2 2 0 0 1 0 2.83 2 2 0 0 1 -2.83 0 l-.06 -.06 a1.65 1.65 0 0 0 -1.82 -.33 1.65 1.65 0 0 0 -1 1.51 V21 a2 2 0 0 1 -2 2 2 2 0 0 1 -2 -2 v-.09 A1.65 1.65 0 0 0 9 19.4 a1.65 1.65 0 0 0 -1.82 .33 l-.06 .06 a2 2 0 0 1 -2.83 0 2 2 0 0 1 0 -2.83 l.06 -.06 a1.65 1.65 0 0 0 .33 -1.82 1.65 1.65 0 0 0 -1.51 -1 H3 a2 2 0 0 1 -2 -2 2 2 0 0 1 2 -2 h.09 A1.65 1.65 0 0 0 4.6 9 a1.65 1.65 0 0 0 -.33 -1.82 l-.06 -.06 a2 2 0 0 1 0 -2.83 2 2 0 0 1 2.83 0 l.06 .06 a1.65 1.65 0 0 0 1.82 .33 H9 a1.65 1.65 0 0 0 1 -1.51 V3 a2 2 0 0 1 2 -2 2 2 0 0 1 2 2 v.09 a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82 -.33 l.06 -.06 a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83 l-.06 .06 a1.65 1.65 0 0 0 -.33 1.82 V9 a1.65 1.65 0 0 0 1.51 1 H21 a2 2 0 0 1 2 2 2 2 0 0 1 -2 2 h-.09 a1.65 1.65 0 0 0 -1.51 1 z"
    readonly property string person: "M20 21 v-2 a4 4 0 0 0 -4 -4 H8 a4 4 0 0 0 -4 4 v2 M12 11 a4 4 0 1 0 0 -8 4 4 0 0 0 0 8 z"
    readonly property string search: "M11 19 a8 8 0 1 0 0 -16 8 8 0 0 0 0 16 zM21 21 l-4.35 -4.35"
    readonly property string close: "M6 6l12 12M18 6L6 18"
    readonly property string bookmark: "M6 3h12v18l-6-4-6 4z"
    // A page with a pencil: drafts.
    readonly property string drafts: "M13 3H6v18h12V8zM13 3v5h5M9 13h4M9 17h2M20.5 12.5l-5.5 5.5-2.5.5.5-2.5 5.5-5.5z"
    readonly property string plus: "M12 5v14M5 12h14"
    readonly property string share: "M4 12 v7 a1 1 0 0 0 1 1 h14 a1 1 0 0 0 1 -1 v-7 M16 6 l-4 -4 -4 4 M12 2 v13"
    readonly property string checkAll: "M18 6L7 17l-5-5M22 10l-7.5 7.5L13 16"
}
