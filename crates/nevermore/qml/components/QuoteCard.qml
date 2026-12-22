import QtQuick
import QtQuick.Layouts
import app.nevermore

// A quoted note inside another note. Plain text only; click to open its thread.
Rectangle {
    id: quote
    property var note: ({})
    signal open(string spec)
    readonly property bool loaded: (quote.note.text || "").length > 0 || (quote.note.author || "").length > 0

    implicitHeight: body.implicitHeight + 20
    radius: Skin.radius / 2
    color: hover.hovered ? Skin.surfaceRaised : Skin.inset
    border.width: 1
    border.color: Skin.line
    Accessible.role: Accessible.Button
    Accessible.name: loaded ? "Quoted note by " + quote.note.author : "Quoted note"
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    // Takes the press for itself: by default the note behind would act on it
    // too. One handler for the name as well: two like this cancel each other.
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: (ev) => {
            const p = quote.mapToItem(who, ev.position)
            if ((quote.note.pubkey || "").length > 0 && who.contains(p)) quote.open("profile:" + quote.note.pubkey)
            else quote.open("thread:" + quote.note.id)
        }
    }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
        spacing: 4
        Text {
            id: who
            Layout.fillWidth: true
            text: quote.loaded ? quote.note.author : "Loading quoted note…"
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }
        Text {
            Layout.fillWidth: true
            visible: quote.loaded && text.length > 0
            text: quote.note.text || ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 5
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
    }
}
