import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A preview card for the first link in a post. Fetching the preview contacts
// the site, so it loads by itself only where media would (you and people you
// follow); otherwise it waits for a click. YouTube links play in the app.
Rectangle {
    id: card
    property string url: ""
    property bool trusted: false
    property bool onScreen: true
    readonly property bool ready: preview.state === "ready"
    readonly property bool isYoutube: preview.youtube
    readonly property bool playing: preview.stream.length > 0
    readonly property bool showImage: ready && preview.image.length > 0

    function hostOf(u) { const m = /^https?:\/\/(?:www\.)?([^\/?#]+)/.exec(u); return m ? m[1] : u }

    implicitHeight: body.implicitHeight
    radius: Skin.radius / 2
    color: hover.hovered ? Skin.surfaceRaised : "transparent"
    border.width: 1
    border.color: Skin.line
    clip: true
    /// False when the link has no preview (the text link is enough).
    readonly property bool available: preview.state !== "none"

    LinkPreview { id: preview; url: card.url }
    // Cards are reused for other posts: a new link starts over, and one
    // whose author becomes trusted loads by itself.
    Component.onCompleted: if (trusted) preview.load()
    // After the preview's own url binding has caught up (same change).
    onUrlChanged: Qt.callLater(() => card.trusted ? preview.load() : preview.clear())
    onTrustedChanged: if (trusted) Qt.callLater(() => preview.load())

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        enabled: !card.playing
        onTapped: {
            if (preview.state === "") preview.load()
            else if (card.isYoutube && card.ready) preview.play()
            else Qt.openUrlExternally(card.url)
        }
    }
    Accessible.role: Accessible.Link
    Accessible.name: (card.ready ? preview.title + ", " : "") + card.hostOf(card.url)

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 0

        // YouTube: a 16:9 thumbnail with a play button, then the player.
        Item {
            visible: card.isYoutube && (card.showImage || card.playing)
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? width * 9 / 16 : 0
            Image {
                anchors.fill: parent
                visible: !card.playing
                source: card.showImage ? preview.image : ""
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                sourceSize.width: 640
            }
            Rectangle {
                visible: !card.playing
                anchors.centerIn: parent
                width: 64; height: 44; radius: 12
                color: Qt.rgba(0, 0, 0, 0.7)
                Text { textFormat: Text.PlainText; anchors.centerIn: parent; text: "▶"; color: "white"; font.pixelSize: 20 }
            }
            Loader {
                anchors.fill: parent
                active: card.playing
                sourceComponent: VideoPlayer {
                    url: preview.stream
                    trusted: true
                    started: true
                    onScreen: card.onScreen
                    Component.onCompleted: MediaPrefs.playing = url
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 10
            spacing: 10
            Image {
                visible: card.showImage && !card.isYoutube
                Layout.preferredWidth: 72
                Layout.preferredHeight: 72
                Layout.alignment: Qt.AlignTop
                source: visible ? preview.image : ""
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                sourceSize.width: 144
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    // Where it really goes first; what the page calls itself after.
                    text: card.hostOf(card.url)
                        + (card.ready && preview.site.length > 0 && preview.site.toLowerCase() !== card.hostOf(card.url).toLowerCase() ? " · " + preview.site : "")
                        + (preview.state === "loading" ? " · loading…" : "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
                Text {
                    visible: card.ready && preview.title.length > 0
                    Layout.fillWidth: true
                    text: preview.title
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    color: Skin.text
                    font.family: Skin.bodyFont
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                }
                Text {
                    visible: card.ready && preview.description.length > 0
                    Layout.fillWidth: true
                    text: preview.description
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 13
                }
                Text {
                    textFormat: Text.PlainText
                    visible: preview.state === ""
                    text: "Show preview (contacts " + card.hostOf(card.url) + ")"
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
                Text {
                    visible: preview.error.length > 0
                    Layout.fillWidth: true
                    text: preview.error
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: Skin.danger
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
            }
        }
    }
}
