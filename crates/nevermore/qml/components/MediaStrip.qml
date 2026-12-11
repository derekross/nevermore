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
    property bool autoload: false
    /// Hex pubkey of the note's author, for Blossom fallbacks.
    property string author: ""
    property bool onScreen: true
    property bool revealed: false
    spacing: 6
    visible: images.length > 0 || videos.length > 0
    readonly property bool allowed: autoload || MediaPrefs.strangerMedia

    function hostOf(url) { const m = /^https?:\/\/([^\/]+)/.exec(url); return m ? m[1] : "an unknown server" }

    Repeater {
        model: strip.images
        Item {
            id: tile
            required property string modelData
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
                onClicked: { viewerLoader.active = true; viewerLoader.item.show(tile.url, "Image from " + strip.hostOf(tile.url)) }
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
        VideoPlayer {
            required property string modelData
            Layout.fillWidth: true
            url: modelData
            trusted: strip.allowed
            onScreen: strip.onScreen
        }
    }
}
