import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Suggests people while you type `@name` in `editor` (a TextArea or
// TextEdit). The editor shows "@Name"; expand() turns each picked name into
// a nostr:nprofile mention when posting.
//
// In the editor:
//   Keys.onShortcutOverride: (e) => mentions.override(e)
//   Keys.onPressed: (e) => { if (mentions.key(e)) return; ... }
Popup {
    id: pop
    required property Item editor
    property var items: []
    property int current: 0
    property string query: ""
    // Where the "@" is in the editor's text.
    property int start: -1
    // "@Name" -> "nostr:nprofile1…", for everything picked in this text.
    property var picked: ({})
    // Insert the nostr: mention itself instead of "@Name" (Markdown sources,
    // where the text is saved as drafts).
    property bool literal: false

    parent: editor
    readonly property rect caret: editor.cursorRectangle
    x: Math.max(0, Math.min(caret.x, editor.width - width))
    y: caret.y + caret.height + 6
    width: 320
    padding: 4
    focus: false
    closePolicy: Popup.CloseOnPressOutsideParent
    background: Rectangle { color: Skin.surfaceRaised; radius: Skin.radius / 2; border.width: 1; border.color: Skin.lineActive }

    /// Forget picked names (the text was cleared or sent).
    function reset() { picked = ({}); close() }

    /// The text with every picked "@Name" written as its nostr: mention.
    function expand(text) {
        const names = Object.keys(picked).sort((a, b) => b.length - a.length)
        for (const n of names) text = text.split(n).join(picked[n])
        return text
    }

    /// Look at the text before the cursor; suggest if it ends in "@word".
    function check() {
        if (!editor.activeFocus) { close(); return }
        // getText counts like cursorPosition does (text may be Markdown or
        // HTML in a rich editor; positions are in the shown document).
        const before = editor.getText(0, editor.cursorPosition)
        const m = before.match(/(^|[\s(\[])@([^\s@]{1,40})$/)
        if (!m) { query = ""; close(); return }
        start = editor.cursorPosition - m[2].length - 1
        if (m[2] !== query) { query = m[2]; ask.restart() }
    }
    Timer { id: ask; interval: 120; onTriggered: Actions.suggestMentions(pop.query) }
    Connections {
        target: pop.editor
        function onTextChanged() { pop.check() }
        function onCursorPositionChanged() { pop.check() }
        function onActiveFocusChanged() { if (!pop.editor.activeFocus) pop.close() }
    }
    Connections {
        target: Actions
        function onMentionsChanged() {
            let r
            try { r = JSON.parse(Actions.mentionsJson) } catch (e) { return }
            if (r.query !== pop.query || pop.query.length === 0) return
            pop.items = r.items
            pop.current = 0
            if (r.items.length > 0) pop.open(); else pop.close()
        }
    }

    function accept(i) {
        const c = items[i]
        if (!c) return
        const name = "@" + c.name
        editor.remove(start, editor.cursorPosition)
        editor.insert(start, (literal ? c.uri : name) + " ")
        if (!literal) { const p = picked; p[name] = c.uri; picked = p }
        query = ""
        close()
    }

    /// Escape closes the list rather than the window around it.
    function override(e) { if (pop.opened && e.key === Qt.Key_Escape) e.accepted = true }
    /// Keys while the list is open; true if handled.
    function key(e) {
        if (!pop.opened) return false
        switch (e.key) {
        case Qt.Key_Down: current = (current + 1) % items.length; break
        case Qt.Key_Up: current = (current + items.length - 1) % items.length; break
        case Qt.Key_Return: case Qt.Key_Enter: case Qt.Key_Tab:
            if (e.modifiers & Qt.ControlModifier) return false
            accept(current); break
        case Qt.Key_Escape: close(); break
        default: return false
        }
        e.accepted = true
        return true
    }

    contentItem: ListView {
        id: list
        implicitHeight: contentHeight
        model: pop.items
        currentIndex: pop.current
        interactive: false
        Accessible.role: Accessible.List
        Accessible.name: "People to mention"
        delegate: ItemDelegate {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width
            // Tall enough for the name and address in any skin's font.
            topPadding: 7
            bottomPadding: 7
            leftPadding: 10
            rightPadding: 12
            height: Math.max(46, implicitContentHeight + topPadding + bottomPadding)
            highlighted: index === pop.current
            onClicked: pop.accept(index)
            Accessible.name: modelData.name + (modelData.nip05 ? ", " + modelData.nip05 : "")
            background: Rectangle { radius: Skin.radius / 3; color: row.highlighted || row.hovered ? Skin.inset : "transparent"
                border.width: row.highlighted ? 1 : 0; border.color: Skin.accent }
            contentItem: RowLayout {
                spacing: 10
                Avatar {
                    Layout.alignment: Qt.AlignVCenter
                    size: 30
                    url: row.modelData.picture
                    name: row.modelData.name
                    // Pictures load only from people you follow (privacy).
                    allowed: row.modelData.follow || MediaPrefs.strangerMedia
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 1
                    Text { textFormat: Text.PlainText; Layout.fillWidth: true; text: row.modelData.name; elide: Text.ElideRight
                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold }
                    Text { textFormat: Text.PlainText; Layout.fillWidth: true; visible: text.length > 0; elide: Text.ElideRight
                        text: row.modelData.nip05.replace(/^_@/, "")
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                }
                Text { textFormat: Text.PlainText; visible: row.modelData.follow; text: "Following"
                    Layout.alignment: Qt.AlignVCenter
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 11 }
            }
        }
    }
}
