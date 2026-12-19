import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtMultimedia
import app.nevermore

// A preview card for the first link in a post. Fetching the preview contacts
// the site, so it loads by itself only where media would (you and people you
// follow); otherwise it waits for a click. YouTube links play in the app,
// and so do songs and episodes from Wavlake and Fountain.
Rectangle {
    id: card
    property string url: ""
    property bool trusted: false
    property bool onScreen: true
    readonly property bool ready: preview.state === "ready"
    readonly property bool isYoutube: preview.youtube
    readonly property bool playing: preview.stream.length > 0
    readonly property bool showImage: ready && preview.image.length > 0
    // A song or an episode: the card is its player.
    readonly property bool isSong: ready && preview.audio.length > 0
    // The audio loads only when you press play (its server sees your address).
    property bool songStarted: false
    property bool inner: false
    // With the proxy set to "Everything" the player can't use it: the song
    // opens in the browser instead.
    readonly property bool songBlocked: Session.proxyEverything
    readonly property bool songActive: songStarted && MediaPrefs.playing === preview.audio
    readonly property bool songPlaying: song.playbackState === MediaPlayer.PlayingState
    onSongActiveChanged: if (!songActive && songPlaying) song.pause()
    function clock(ms) {
        const s = Math.floor(ms / 1000), h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), r = s % 60
        return (h > 0 ? h + ":" + (m < 10 ? "0" : "") : "") + m + ":" + (r < 10 ? "0" : "") + r
    }
    function toggleSong() {
        if (songBlocked) { Qt.openUrlExternally(card.url); return }
        if (songPlaying) { song.pause(); return }
        MediaPrefs.playing = preview.audio
        if (!songStarted) songStarted = true
        else song.play()
    }
    MediaPlayer {
        id: song
        source: card.songStarted && card.isSong && !card.songBlocked ? preview.audio : ""
        audioOutput: AudioOutput {}
        onMediaStatusChanged: if (card.songActive && mediaStatus === MediaPlayer.LoadedMedia) play()
        onPlaybackStateChanged: if (playbackState === MediaPlayer.StoppedState && card.songActive && position > 0) MediaPrefs.playing = ""
    }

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
    onUrlChanged: { card.songStarted = false; Qt.callLater(() => card.trusted ? preview.load() : preview.clear()) }
    onTrustedChanged: if (trusted) Qt.callLater(() => preview.load())

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        enabled: !card.playing
        onTapped: {
            // The press was on one of the card's own controls (the progress
            // bar, "Open on…"): theirs, not a press on the card.
            if (card.inner) { card.inner = false; return }
            if (preview.state === "") preview.load()
            else if (card.isYoutube && card.ready) preview.play()
            else if (card.isSong) card.toggleSong()
            else Qt.openUrlExternally(card.url)
        }
    }
    Accessible.role: Accessible.Link
    Accessible.name: (card.isSong ? (card.songPlaying ? "Pause " : "Play ") : "") + (card.ready ? preview.title + ", " : "") + card.hostOf(card.url)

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
                // A song: play and pause over its cover.
                Rectangle {
                    visible: card.isSong
                    anchors.centerIn: parent
                    width: 36; height: 36; radius: 18
                    color: Qt.rgba(0, 0, 0, 0.7)
                    Text {
                        textFormat: Text.PlainText; anchors.centerIn: parent; color: "white"; font.pixelSize: 14
                        text: card.songBlocked ? "↗" : card.songPlaying ? "❚❚" : "▶"
                    }
                }
            }
            // A song with no cover still needs its button.
            Rectangle {
                visible: card.isSong && !card.showImage
                Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 18
                Layout.alignment: Qt.AlignTop
                color: Skin.accent
                Text {
                    textFormat: Text.PlainText; anchors.centerIn: parent; color: Skin.onAccent; font.pixelSize: 14
                    text: card.songBlocked ? "↗" : card.songPlaying ? "❚❚" : "▶"
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    // What the page calls itself, then where it really goes
                    // (the preview's site line always ends with the host).
                    text: (card.ready && preview.site.length > 0 ? preview.site : card.hostOf(card.url))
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
                // A song: where it is, and a way to move through it.
                RowLayout {
                    visible: card.isSong && card.songStarted && !card.songBlocked
                    Layout.fillWidth: true
                    spacing: 8
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 4
                        radius: 2
                        color: Skin.line
                        Rectangle {
                            width: song.duration > 0 ? parent.width * song.position / song.duration : 0
                            height: parent.height; radius: 2; color: Skin.accent
                        }
                        MouseArea {
                            anchors.fill: parent
                            anchors.margins: -8
                            cursorShape: Qt.PointingHandCursor
                            onPressed: card.inner = true
                            onClicked: (m) => { if (song.duration > 0) song.position = song.duration * Math.max(0, Math.min(1, (m.x - 8) / parent.width)) }
                        }
                    }
                    Text {
                        textFormat: Text.PlainText
                        text: card.clock(song.position) + (song.duration > 0 ? " / " + card.clock(song.duration) : "")
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                    }
                }
                Text {
                    visible: card.isSong
                    textFormat: Text.PlainText
                    text: card.songBlocked ? "Not played here: audio can't go through your proxy. Opens in your browser."
                        : "Open on " + card.hostOf(card.url) + " ↗"
                    color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 12
                    TapHandler { onPressedChanged: if (pressed) card.inner = true; onTapped: Qt.openUrlExternally(card.url) }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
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
