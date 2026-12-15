import QtQuick
import QtCore
import app.nevermore

// Lenore, docked at the right edge of the window: outside the decks, so the
// conversation survives switching decks, and nothing opened from the rail or
// a link replaces it. Hiding keeps the conversation (and the assistant
// program) alive. Each computer keeps its own: Lenore runs on a program
// installed here.
Item {
    id: dock
    signal linkActivated(string link)

    property Settings prefs: Settings {
        category: "lenore"
        property bool open: false
        property int width: 380
    }
    readonly property bool shown: prefs.open
    readonly property int minWidth: 320
    readonly property int maxWidth: 720

    function show() { prefs.open = true }
    function hide() { prefs.open = false }
    function toggle() { prefs.open = !prefs.open }
    /// Show Lenore and ask: right away, or once the conversation has loaded.
    function ask(q) {
        show()
        pending = pending.concat([q])
        Qt.callLater(flush)
    }
    property var pending: []
    function flush() {
        const v = column.bodyItem
        if (!v || pending.length === 0) return
        const qs = pending; pending = []
        qs.forEach(q => v.ask(q))
    }

    visible: shown
    implicitWidth: shown ? Math.max(minWidth, Math.min(maxWidth, prefs.width)) : 0

    DeckColumn {
        id: column
        anchors.fill: parent
        title: "Lenore"
        subtitle: Decks.assistant.length > 0 ? "Runs on " + Decks.assistant : "Not set up on this computer"
        active: true
        model: null
        // Made once and kept (its own 🗑 starts a new conversation).
        body: assistantView
        onBodyItemChanged: dock.flush()
        onLinkActivated: (link) => dock.linkActivated(link)
        Component { id: assistantView; AssistantView { onLinkActivated: (link) => dock.linkActivated(link) } }
        titleActions: Component {
            IconButton { iconPath: Icons.close; label: "Hide Lenore"; onClicked: dock.hide() }
        }
    }

    // Drag the left edge to make Lenore wider or narrower.
    Item {
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom; leftMargin: -4 }
        width: 8
        HoverHandler { cursorShape: Qt.SizeHorCursor }
        DragHandler {
            id: resize
            target: null
            xAxis.enabled: true
            yAxis.enabled: false
            property int startWidth: 0
            onActiveChanged: if (active) startWidth = dock.implicitWidth
            onTranslationChanged: dock.prefs.width = Math.max(dock.minWidth, Math.min(dock.maxWidth, Math.round(startWidth - translation.x)))
        }
    }
}
