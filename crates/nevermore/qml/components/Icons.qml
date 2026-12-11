pragma Singleton
import QtQuick

// Stroke icon paths on a 24×24 grid.
QtObject {
    readonly property string compose: "M4 20l4-1 11-11-3-3L5 16z"
    readonly property string decks: "M3 4h5v16H3zM10 4h5v16h-5zM17 4h4v16h-4z"
    readonly property string messages: "M4 5h16v11H9l-5 4z"
    readonly property string bell: "M6 16V11a6 6 0 0112 0v5l2 2H4zM10 20h4"
    readonly property string sparkle: "M12 3l2 5 5 2-5 2-2 5-2-5-5-2 5-2z"
    readonly property string mic: "M9 4h6v9a3 3 0 01-6 0zM5 12a7 7 0 0014 0M12 19v2"
    // Gear (Feather icons, MIT).
    readonly property string settings: "M12 15a3 3 0 100-6 3 3 0 000 6zM19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-2 2 2 2 0 01-2-2v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83 0 2 2 0 010-2.83l.06-.06a1.65 1.65 0 00.33-1.82 1.65 1.65 0 00-1.51-1H3a2 2 0 01-2-2 2 2 0 012-2h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 010-2.83 2 2 0 012.83 0l.06.06a1.65 1.65 0 001.82.33H9a1.65 1.65 0 001-1.51V3a2 2 0 012-2 2 2 0 012 2v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 0 2 2 0 010 2.83l-.06.06a1.65 1.65 0 00-.33 1.82V9a1.65 1.65 0 001.51 1H21a2 2 0 012 2 2 2 0 01-2 2h-.09a1.65 1.65 0 00-1.51 1z"
    readonly property string person: "M20 21v-2a4 4 0 00-4-4H8a4 4 0 00-4 4v2M12 11a4 4 0 100-8 4 4 0 000 8z"
    readonly property string search: "M11 19a8 8 0 100-16 8 8 0 000 16zM21 21l-4.35-4.35"
    readonly property string close: "M6 6l12 12M18 6L6 18"
    readonly property string bookmark: "M6 3h12v18l-6-4-6 4z"
    readonly property string plus: "M12 5v14M5 12h14"
}
