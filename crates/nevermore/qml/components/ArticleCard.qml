import QtQuick
import QtQuick.Layouts
import app.nevermore

// An article: its header picture, title and summary. The same card in the
// Articles column and in a note that links one. Click to read it.
Rectangle {
    id: ac
    property string at: ""
    property string title: ""
    property string summary: ""
    property string image: ""
    /// Who wrote it, where the row around the card doesn't already say.
    property string author: ""
    /// Whether the picture may load (Settings › Media).
    property bool allowed: false
    property bool onScreen: true
    signal open(string spec)

    implicitHeight: body.implicitHeight + 24
    color: hover.hovered ? Skin.surfaceRaised : Skin.inset
    radius: Skin.pill > 0 ? 14 : Skin.radius / 3
    border.width: 1
    border.color: Skin.line
    Accessible.role: Accessible.Button
    Accessible.name: "Article" + (title.length > 0 ? ": " + title : "") + (author.length > 0 ? ", by " + author : "")
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    // Takes the press for itself: by default the note behind would act on it too.
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: ac.open("article:" + ac.at) }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
        spacing: 6
        Image {
            id: header
            readonly property bool wanted: ac.allowed && ac.image.length > 0
            visible: wanted && status !== Image.Error
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? Math.round(width * 0.45) : 0
            Layout.bottomMargin: 4
            source: wanted && ac.onScreen ? ac.image : ""
            sourceSize.width: 800
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            clip: true
        }
        Text {
            Layout.fillWidth: true
            text: "Article" + (ac.author.length > 0 ? "  ·  " + ac.author : "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.accent
            font.family: Skin.bodyFont
            font.pixelSize: 11
            font.weight: Font.DemiBold
        }
        Text {
            Layout.fillWidth: true
            // Not found (yet): opening it looks further.
            text: ac.title.length > 0 ? ac.title : "Read the article"
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.bodySize + 3
            font.weight: Font.DemiBold
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: ac.summary
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 4
            elide: Text.ElideRight
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
    }
}
