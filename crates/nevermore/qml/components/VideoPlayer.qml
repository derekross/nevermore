import QtQuick
import QtQuick.Controls.Basic
import QtMultimedia
import app.nevermore

// Inline video. From people you follow it autoplays (muted at first) while on
// screen; from others it waits for a click, since loading it reveals your IP.
// Only one video plays at a time. Unmuting remembers "start with sound".
Rectangle {
    id: player
    property string url: ""
    property bool trusted: false
    property bool onScreen: true
    property bool started: trusted && MediaPrefs.autoplayVideos
    /// Take the playing slot when shown (a stream you opened on purpose).
    property bool claim: false
    readonly property bool active: started && onScreen && MediaPrefs.playing === url
    implicitHeight: 240
    color: "black"
    radius: Skin.radius / 3
    clip: true

    function hostOf(u) { const m = /^https?:\/\/([^\/]+)/.exec(u); return m ? m[1] : "an unknown server" }

    onOnScreenChanged: if (onScreen && started && MediaPrefs.playing === "") MediaPrefs.playing = url
    Component.onCompleted: if (started && onScreen && (claim || MediaPrefs.playing === "")) MediaPrefs.playing = url
    onUrlChanged: if (claim && started && url.length > 0) MediaPrefs.playing = url
    // (Whether you follow the host can be known after the URL.)
    onStartedChanged: if (claim && started && url.length > 0) MediaPrefs.playing = url
    onActiveChanged: active ? media.play() : media.pause()

    MediaPlayer {
        id: media
        source: player.started ? player.url : ""
        loops: MediaPlayer.Infinite
        videoOutput: output
        audioOutput: AudioOutput { muted: MediaPrefs.videoMuted }
        // play() can run before the source is set: start once it's loaded.
        onMediaStatusChanged: if (player.active && mediaStatus === MediaPlayer.LoadedMedia) play()
    }
    VideoOutput { id: output; anchors.fill: parent; fillMode: VideoOutput.PreserveAspectFit }

    // Not started (someone you don't follow, or autoplay off): a play button.
    Button {
        id: playButton
        anchors.fill: parent
        visible: !player.started
        text: "▶  Play video from " + player.hostOf(player.url)
        onClicked: { player.started = true; MediaPrefs.playing = player.url }
        contentItem: Text {
            textFormat: Text.PlainText; text: playButton.text; color: "white"; font.family: Skin.bodyFont; font.pixelSize: 14
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideMiddle }
        background: Rectangle { color: "#111"; border.width: playButton.visualFocus ? 2 : 0; border.color: Skin.link }
    }

    Row {
        visible: player.started
        anchors { right: parent.right; bottom: parent.bottom; margins: 8 }
        spacing: 6
        Button {
            id: pauseButton
            text: player.active && media.playbackState === MediaPlayer.PlayingState ? "Pause" : "Play"
            onClicked: {
                if (player.active) { MediaPrefs.playing = "" } else { MediaPrefs.playing = player.url }
            }
            contentItem: Text { textFormat: Text.PlainText; text: pauseButton.text; color: "white"; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitWidth: 56; implicitHeight: 28; radius: 14; color: Qt.rgba(0, 0, 0, 0.6) }
        }
        Button {
            id: soundButton
            text: MediaPrefs.videoMuted ? "Unmute" : "Mute"
            // Remembered for every video, now and next time.
            onClicked: MediaPrefs.videoMuted = !MediaPrefs.videoMuted
            contentItem: Text { textFormat: Text.PlainText; text: soundButton.text; color: "white"; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitWidth: 64; implicitHeight: 28; radius: 14; color: Qt.rgba(0, 0, 0, 0.6) }
        }
    }
}
