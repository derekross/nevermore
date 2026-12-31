import QtQuick
import app.nevermore

// The text cursor for long texts (a TextArea's cursorDelegate). Qt's own is
// one pixel wide and keeps blinking to its old beat when you click somewhere
// else, so it can be hidden just as you look for it. This one is wider and
// shows at once wherever it lands, then blinks.
//
//   TextArea { id: box; cursorDelegate: Caret { textArea: box } }
Rectangle {
    id: caret
    required property Item textArea
    property bool lit: true
    readonly property int beat: Qt.styleHints.cursorFlashTime / 2

    width: 2
    color: Skin.link
    visible: textArea.cursorVisible && lit

    function show() { lit = true; if (blink.running) blink.restart() }
    Timer {
        id: blink
        interval: Math.max(1, caret.beat)
        repeat: true
        // A flash time of 0 means the system wants no blinking.
        running: caret.beat > 0 && caret.textArea.cursorVisible
        onTriggered: caret.lit = !caret.lit
        onRunningChanged: caret.lit = true
    }
    Connections {
        target: caret.textArea
        function onCursorPositionChanged() { caret.show() }
        function onPressed() { caret.show() }
    }
}
