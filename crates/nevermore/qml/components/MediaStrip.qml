import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Images attached to a note. Loading an image tells its server your IP, so
// images only load on their own from people you follow (and yourself);
// anyone else's wait behind a "Show" button.
ColumnLayout {
    id: strip
    property var images: []
    property var videos: []
    /// Each video's width / height where the note states it ("0.5625,0").
    property string videoShapes: ""
    property bool autoload: false
    /// Hex pubkey of the note's author, for Blossom fallbacks.
    property string author: ""
    property bool onScreen: true
    /// The note these belong to: "Show" is for that note only (cards are
    /// recycled, and the next note's media is someone else's).
    property string noteId: ""
    onNoteIdChanged: revealed = false
    property bool revealed: false
    spacing: 6
    visible: images.length > 0 || videos.length > 0
    readonly property bool allowed: autoload || MediaPrefs.strangerMedia

    // Everything in the post for the large view: pictures, then videos.
    function gallery() {
        return strip.images.map(u => ({ url: u, video: false })).concat(strip.videos.map(u => ({ url: u, video: true, trusted: strip.allowed })))
    }
    function openAt(i, url) {
        const list = gallery()
        if (url) list[i] = { url: url, video: list[i].video, trusted: true }  // a Blossom spare in use, or a video you started
        viewerLoader.active = true
        viewerLoader.item.showAll(list, i, "From " + strip.hostOf(list[i].url))
    }
    function hostOf(url) { const m = /^https?:\/\/([^\/]+)/.exec(url); return m ? m[1] : "an unknown server" }

    Repeater {
        model: strip.images
        Item {
            id: tile
            required property string modelData
            required property int index
            // The URL in use: the original, or a copy on another of the
            // author's Blossom servers if the original fails.
            property string url: modelData
            property var spares: []
            property bool asked: false
            Layout.fillWidth: true
            readonly property var shown: gif ? anim : img
            function failed() {
                if (spares.length > 0) { url = spares[0]; spares = spares.slice(1) }
                else if (!asked && strip.author.length > 0) { asked = true; Actions.findFallbacks(modelData, strip.author) }
            }
            Connections {
                target: Actions
                function onFallbacksFound(url, json) {
                    if (url !== tile.modelData) return
                    const list = JSON.parse(json)
                    if (list.length > 0) { tile.url = list[0]; tile.spares = list.slice(1) }
                }
            }
            Layout.preferredHeight: loaded ? Math.min(360, Math.max(120, shown.implicitHeight * (width / Math.max(1, shown.implicitWidth)))) : 56
            readonly property bool loaded: strip.allowed || strip.revealed
            readonly property bool gif: /\.gif$/i.test(modelData.split("?")[0])

            // GIFs animate (Settings › Media) while on screen.
            AnimatedImage {
                id: anim
                anchors.fill: parent
                visible: parent.loaded && parent.gif
                source: parent.loaded && parent.gif ? parent.url : ""
                onStatusChanged: if (status === Image.Error) tile.failed()
                playing: MediaPrefs.autoplayGifs && strip.onScreen
                asynchronous: true
                cache: true
                fillMode: Image.PreserveAspectCrop
            }
            Image {
                id: img
                anchors.fill: parent
                visible: parent.loaded && !parent.gif
                source: parent.loaded && !parent.gif ? parent.url : ""
                onStatusChanged: if (status === Image.Error) tile.failed()
                asynchronous: true
                cache: true
                fillMode: Image.PreserveAspectCrop
                sourceSize.width: 900
                Accessible.role: Accessible.Graphic
                Accessible.name: "Image from " + strip.hostOf(parent.modelData)
                Rectangle {
                    anchors.fill: parent
                    visible: img.status !== Image.Ready && !img.parent.gif
                    color: Skin.surfaceRaised
                    Text {
                        textFormat: Text.PlainText
                        anchors.centerIn: parent
                        text: img.status === Image.Error ? "Couldn't load the image" : "Loading…"
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    }
                }
            }

            Button {
                id: reveal
                anchors.fill: parent
                visible: !parent.loaded
                text: "Image from " + strip.hostOf(parent.modelData) + "  ·  Show"
                onClicked: strip.revealed = true
                contentItem: Text {
                    textFormat: Text.PlainText; text: reveal.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideMiddle }
                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                    border.width: reveal.visualFocus ? 2 : 1; border.color: reveal.visualFocus ? Skin.link : Skin.line }
            }
            // Click a picture to see it large.
            MouseArea {
                anchors.fill: parent
                visible: parent.loaded
                cursorShape: Qt.PointingHandCursor
                onClicked: strip.openAt(tile.index, tile.url)
            }
        }
    }
    // The large view, made only when it's opened. (Hidden: takes no room.)
    Loader {
        id: viewerLoader
        visible: false
        active: false
        sourceComponent: ImageViewer { onClosed: viewerLoader.active = false }
    }

    Repeater {
        model: strip.videos
        // The full width of the note; the video takes what its shape needs.
        Item {
            id: slot
            required property string modelData
            required property int index
            Layout.fillWidth: true
            Layout.preferredHeight: clip.box.height
            VideoPlayer {
                id: clip
                // Tall videos stop at most of the window's height, to stay in view whole.
                readonly property size box: fitted(slot.width, Math.max(240, (slot.Window.height || 800) * 0.7))
                width: box.width
                height: box.height
                statedShape: Number(strip.videoShapes.split(",")[slot.index]) || 0
                url: slot.modelData
                trusted: strip.allowed
                onScreen: strip.onScreen && !(viewerLoader.item && viewerLoader.item.opened)
                // Open it (and the post's other media) large.
                IconButton {
                    visible: strip.allowed || clip.started
                    anchors { top: parent.top; right: parent.right; margins: 6 }
                    iconPath: "M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"
                    label: strip.images.length + strip.videos.length > 1 ? "View large (all media in this post)" : "View large"
                    onClicked: strip.openAt(strip.images.length + slot.index, clip.started ? clip.url : "")
                }
            }
        }
    }
}
