import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// Spell check for a text editor (TextArea or TextField): a wavy line under
// each misspelled word, and a right-click menu with suggestions, "Add to
// dictionary", and cut/copy/paste. Put it inside the editor and hand the
// editor its menu:
//
//   TextArea {
//       id: box
//       SpellCheck { id: spell; editor: box }
//       ContextMenu.menu: spell.menu
//       ContextMenu.onRequested: (p) => spell.prepare(p)
//   }
//
// Checking happens on this computer, a moment after typing stops.
Item {
    id: sc
    required property Item editor
    // Off for fields that aren't prose (the menu still works).
    property bool checking: true
    // Paste from the menu (the note composer also attaches copied pictures).
    property var pasteWith: null
    readonly property alias menu: menu

    anchors.fill: parent

    // The editor's plain text (rich text editors included): positions match.
    property string current: ""
    readonly property var misses: {
        try { return JSON.parse(spell.missesJson || "[]") } catch (e) { return [] }
    }
    // Lines only for the text they were found in; typing hides them until
    // the next check.
    readonly property bool live: checking && misses.length > 0 && spell.checkedText === current
    // The misspelled word the menu is for, if any.
    property var target: null

    Spell { id: spell }

    function rectAt(pos, width, height) { return sc.editor.positionToRectangle(pos) }
    function plainText() { return sc.editor.getText(0, sc.editor.length) }
    function refresh() { sc.current = plainText(); if (sc.checking) debounce.restart() }
    Timer { id: debounce; interval: 350; onTriggered: spell.check(sc.current) }
    Connections {
        target: sc.editor
        function onTextChanged() { sc.refresh() }
    }
    Component.onCompleted: refresh()
    onCheckingChanged: refresh()

    // The menu is about to open at `pos` (editor coordinates).
    function prepare(pos) {
        const at = sc.editor.positionAt(pos.x, pos.y)
        sc.target = null
        if (sc.live) {
            for (const m of sc.misses) {
                if (at >= m.start && at <= m.end) { sc.target = m; break }
            }
        }
        if (sc.target) spell.suggest(sc.target.word)
    }
    function replace(word) {
        const t = sc.target
        if (!t) return
        sc.editor.remove(t.start, t.end)
        sc.editor.insert(t.start, word)
        sc.editor.cursorPosition = t.start + word.length
        sc.target = null
    }

    Repeater {
        model: sc.live ? sc.misses : []
        Canvas {
            id: wave
            required property var modelData
            // Re-measured when the editor reflows (its size is passed in).
            readonly property rect a: sc.rectAt(modelData.start, sc.editor.width, sc.editor.height)
            readonly property rect b: sc.rectAt(modelData.end, sc.editor.width, sc.editor.height)
            x: a.x
            y: a.y + a.height - 2
            width: Math.max(4, Math.abs(b.y - a.y) < 1 ? b.x - a.x : sc.editor.width - a.x - 8)
            height: 4
            onWidthChanged: requestPaint()
            onPaint: {
                const c = getContext("2d")
                c.reset()
                c.strokeStyle = Skin.danger
                c.lineWidth = 1.2
                c.beginPath()
                c.moveTo(0, 3)
                for (let x = 0; x <= width; x += 2) c.lineTo(x, (x / 2) % 2 === 0 ? 3 : 1)
                c.stroke()
            }
        }
    }

    PopMenu {
        id: menu
        readonly property var suggestions: {
            if (!sc.target || spell.suggestedFor !== sc.target.word) return []
            try { return JSON.parse(spell.suggestionsJson || "[]") } catch (e) { return [] }
        }
        Repeater {
            model: 5
            PopItem {
                required property int index
                visible: index < menu.suggestions.length
                height: visible ? implicitHeight : 0
                text: menu.suggestions[index] || ""
                font.weight: Font.DemiBold
                onTriggered: sc.replace(text)
            }
        }
        PopItem {
            visible: !!sc.target && spell.suggestedFor === sc.target.word && menu.suggestions.length === 0
            height: visible ? implicitHeight : 0
            enabled: false
            text: "No suggestions"
        }
        PopItem {
            visible: !!sc.target
            height: visible ? implicitHeight : 0
            text: sc.target ? "Add “" + sc.target.word + "” to dictionary" : ""
            onTriggered: { spell.learn(sc.target.word); sc.target = null }
        }
        PopSeparator { visible: !!sc.target; height: visible ? implicitHeight : 0 }
        PopItem { text: "Cut"; enabled: sc.editor.selectedText.length > 0 && !sc.editor.readOnly; onTriggered: sc.editor.cut() }
        PopItem { text: "Copy"; enabled: sc.editor.selectedText.length > 0; onTriggered: sc.editor.copy() }
        PopItem { text: "Paste"; enabled: sc.editor.canPaste; onTriggered: sc.pasteWith ? sc.pasteWith() : sc.editor.paste() }
        PopItem { text: "Select all"; onTriggered: sc.editor.selectAll() }
    }
}
