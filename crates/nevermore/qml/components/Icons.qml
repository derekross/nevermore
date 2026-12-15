pragma Singleton
import QtQuick

// Stroke icon paths on a 24×24 grid.
QtObject {
    readonly property string compose: "M4 20l4-1 11-11-3-3L5 16z"
    readonly property string decks: "M3 4h5v16H3zM10 4h5v16h-5zM17 4h4v16h-4z"
    readonly property string messages: "M4 5h16v11H9l-5 4z"
    readonly property string bell: "M6 16V11a6 6 0 0112 0v5l2 2H4zM10 20h4"
    readonly property string sparkle: "M12 3l2 5 5 2-5 2-2 5-2-5-5-2 5-2z"
    readonly property string photo: "M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 6M15 8.5a1.5 1.5 0 103 0 1.5 1.5 0 10-3 0"
    readonly property string smile: "M3 12a9 9 0 1018 0 9 9 0 10-18 0M8 14c1.5 2.2 6.5 2.2 8 0M9 9v1M15 9v1"
    readonly property string warning: "M12 3l10 18H2zM12 10v4M12 17v.5"
    // Pickaxe (Lucide, ISC).
    readonly property string pickaxe: "M14.531 12.469 6.619 20.38a1 1 0 1 1-3-3l7.912-7.912M15.686 4.314A12.5 12.5 0 0 0 5.461 2.958 1 1 0 0 0 5.58 4.71a22 22 0 0 1 6.318 3.393M17.7 3.7a1 1 0 0 0-1.4 0l-4.6 4.6a1 1 0 0 0 0 1.4l2.6 2.6a1 1 0 0 0 1.4 0l4.6-4.6a1 1 0 0 0 0-1.4zM19.686 8.314a12.501 12.501 0 0 1 1.356 10.225 1 1 0 0 1-1.751-.119 22 22 0 0 0-3.393-6.319"
    readonly property string stop: "M7 7h10v10H7z"
    readonly property string play: "M8 5l11 7-11 7z"
    readonly property string pause: "M8 5v14M16 5v14"
    readonly property string redo: "M4 12a8 8 0 1 0 2.5-5.8M4 4v4h4"
    readonly property string mic: "M9 4h6v9a3 3 0 01-6 0zM5 12a7 7 0 0014 0M12 19v2"
    // Gear (Feather icons, MIT).
    readonly property string settings: "M12 15a3 3 0 100-6 3 3 0 000 6zM19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-2 2 2 2 0 01-2-2v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83 0 2 2 0 010-2.83l.06-.06a1.65 1.65 0 00.33-1.82 1.65 1.65 0 00-1.51-1H3a2 2 0 01-2-2 2 2 0 012-2h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 010-2.83 2 2 0 012.83 0l.06.06a1.65 1.65 0 001.82.33H9a1.65 1.65 0 001-1.51V3a2 2 0 012-2 2 2 0 012 2v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 0 2 2 0 010 2.83l-.06.06a1.65 1.65 0 00-.33 1.82V9a1.65 1.65 0 001.51 1H21a2 2 0 012 2 2 2 0 01-2 2h-.09a1.65 1.65 0 00-1.51 1z"
    readonly property string person: "M20 21v-2a4 4 0 00-4-4H8a4 4 0 00-4 4v2M12 11a4 4 0 100-8 4 4 0 000 8z"
    readonly property string search: "M11 19a8 8 0 100-16 8 8 0 000 16zM21 21l-4.35-4.35"
    readonly property string close: "M6 6l12 12M18 6L6 18"
    readonly property string bookmark: "M6 3h12v18l-6-4-6 4z"
    // A page with a pencil: drafts.
    readonly property string drafts: "M13 3H6v18h12V8zM13 3v5h5M9 13h4M9 17h2M20.5 12.5l-5.5 5.5-2.5.5.5-2.5 5.5-5.5z"
    readonly property string plus: "M12 5v14M5 12h14"
    readonly property string share: "M4 12v7a1 1 0 001 1h14a1 1 0 001-1v-7M16 6l-4-4-4 4M12 2v13"
    readonly property string checkAll: "M18 6L7 17l-5-5M22 10l-7.5 7.5L13 16"
}
