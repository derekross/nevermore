import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// The emoji (see EmojiGrid) in a popup beside the button that opened it.
Popup {
    id: picker
    signal picked(string text, string code, string url)
    // Only plain emoji: no custom ones (for reactions in settings).
    property bool standardOnly: false

    width: 360
    height: Math.min(400, parent && parent.Window.window ? parent.Window.window.height - 24 : 400)
    padding: 10
    // Never past the window's edges (Qt moves it inside).
    margins: 8
    // Below the button that opened it, or above when there isn't room.
    property Item anchorItem: parent
    onAboutToShow: {
        const w = anchorItem ? anchorItem.Window.window : null
        if (!w) return
        const top = anchorItem.mapToItem(null, 0, 0).y
        const below = top + anchorItem.height + 6 + height
        y = below <= w.height - 8 || top - 6 - height < 8 ? anchorItem.height + 6 : -height - 6
    }
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Skin.surfaceRaised; radius: Skin.radius / 2; border.width: 1; border.color: Skin.lineActive }

    onOpened: grid.start()
    contentItem: EmojiGrid {
        id: grid
        standardOnly: picker.standardOnly
        onPicked: (text, code, url) => { picker.picked(text, code, url); picker.close() }
    }
}
