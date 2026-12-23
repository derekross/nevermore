import QtQuick
import QtQuick.Layouts
import app.nevermore

// A note an assistant answer points to: author, text, link preview and
// media, as a card. Click anywhere on it to open the note.
Rectangle {
    id: np
    property var note: ({})
    signal open(string spec)
    readonly property bool ready: !np.note.loading && !np.note.missing

    implicitHeight: body.implicitHeight + 20
    radius: Skin.radius / 2
    color: hover.hovered && ready ? Skin.surfaceRaised : Skin.inset
    border.width: 1
    border.color: Skin.line
    Accessible.role: Accessible.Button
    Accessible.name: ready ? "Note by " + (np.note.by ? np.note.by.name : "") : "Note"
    HoverHandler { id: hover; cursorShape: np.ready ? Qt.PointingHandCursor : Qt.ArrowCursor }
    TapHandler { enabled: np.ready; onTapped: np.open("thread:" + np.note.id) }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
        spacing: 6
        Text {
            visible: !np.ready
            Layout.fillWidth: true
            text: np.note.missing ? "Couldn't find this note on your relays." : "Loading note…"
            textFormat: Text.PlainText
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
            font.italic: true
        }
        RowLayout {
            visible: np.ready
            Layout.fillWidth: true
            spacing: 8
            Avatar {
                size: 24
                url: np.note.by ? np.note.by.picture : ""
                shape: np.note.by ? np.note.by.shape : ""
                name: np.note.by ? np.note.by.name : ""
                allowed: !!np.note.trusted || MediaPrefs.strangerMedia
            }
            Text {
                Layout.fillWidth: true
                text: np.note.by ? np.note.by.name : ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
                font.weight: Font.DemiBold
            }
        }
        Text {
            Layout.fillWidth: true
            visible: np.ready && text.length > 0
            text: np.note.text || ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 6
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        LinkCard {
            Layout.fillWidth: true
            visible: np.ready && (np.note.link || "").length > 0 && available
            url: np.note.link || ""
            onOpenHere: (link) => np.open(link)
            trusted: !!np.note.trusted
        }
        MediaStrip {
            Layout.fillWidth: true
            visible: np.ready
            images: np.note.images || []
            videos: np.note.videos || []
            autoload: !!np.note.trusted
            author: np.note.by ? np.note.by.pubkey : ""
            noteId: np.note.id || ""
        }
    }
}
