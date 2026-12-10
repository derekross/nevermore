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
    readonly property string settings: "M12 9a3 3 0 100 6 3 3 0 000-6zM12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"
    readonly property string close: "M6 6l12 12M18 6L6 18"
    readonly property string plus: "M12 5v14M5 12h14"
}
