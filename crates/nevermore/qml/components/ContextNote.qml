import QtQuick
import QtQuick.Layouts
import app.nevermore

// What a like, zap or reply is about: a short excerpt of that note under a
// bar, "Your note" when it's yours. Click to open it in its thread.
Item {
    id: ctx
    property var note: ({})
    signal open(string spec)
    readonly property bool loaded: (note.text || "").length > 0 || (note.author || "").length > 0
    readonly property bool mine: loaded && Session.hex.length > 0 && note.pubkey === Session.hex

    implicitHeight: col.implicitHeight + 8
    Accessible.role: Accessible.Button
    Accessible.name: (mine ? "Your note: " : "Note by " + (note.author || "") + ": ") + (note.text || "")

    Rectangle {
        width: 2
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom; topMargin: 4; bottomMargin: 4 }
        color: hover.hovered ? Skin.accent : Skin.lineActive
    }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: ctx.open("thread:" + ctx.note.id) }

    ColumnLayout {
        id: col
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 12; topMargin: 4 }
        spacing: 2
        Text {
            Layout.fillWidth: true
            text: !ctx.loaded ? "Loading the note…" : ctx.mine ? "Your note" : ctx.note.author
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 3
        }
        Text {
            Layout.fillWidth: true
            visible: ctx.loaded && text.length > 0
            text: ctx.note.text || ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
            color: hover.hovered ? Skin.text : Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
    }
}
