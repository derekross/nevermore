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
    /// At least half of the video is actually in view (inside every
    /// scrolling area around it), not just its card being near the screen.
    property bool seen: false
    readonly property bool active: started && seen && MediaPrefs.playing === url
    implicitHeight: 240
    color: "black"
    radius: Skin.radius / 3
    clip: true

    function hostOf(u) { const m = /^https?:\/\/([^\/]+)/.exec(u); return m ? m[1] : "an unknown server" }

    function measure() {
        if (!onScreen || !player.visible || !player.Window.window || width <= 0 || height <= 0) return false
        const win = player.Window.window
        let r = player.mapToItem(null, 0, 0, width, height)
        let x1 = Math.max(r.x, 0), y1 = Math.max(r.y, 0), x2 = Math.min(r.x + r.width, win.width), y2 = Math.min(r.y + r.height, win.height)
        // Clip by every scrolling area (columns, lists) and clipped parent.
        for (let p = player.parent; p; p = p.parent) {
            if (p.contentY === undefined && !p.clip) continue
            const f = p.mapToItem(null, 0, 0, p.width, p.height)
            x1 = Math.max(x1, f.x); y1 = Math.max(y1, f.y); x2 = Math.min(x2, f.x + f.width); y2 = Math.min(y2, f.y + f.height)
        }
        if (x2 <= x1 || y2 <= y1) return false
        const shown = (x2 - x1) * (y2 - y1), whole = width * height
        // Half the video, or (for a very tall one) most of the space it has.
        return shown >= whole * 0.5 || (y2 - y1) >= win.height * 0.6
    }
    function check() {
        const now = measure()
        if (now === seen) return
        seen = now
        if (seen && started && (claim || MediaPrefs.playing === "")) MediaPrefs.playing = url
        // Leaving view frees the slot for the next video you scroll to.
        if (!seen && !claim && (MediaPrefs.playing === url || MediaPrefs.playing === "paused:" + url)) MediaPrefs.playing = ""
    }
    // Cheap: runs only for the few players whose card is near the screen.
    Timer { interval: 200; repeat: true; running: player.started && player.onScreen; triggeredOnStart: true; onTriggered: player.check() }
    onOnScreenChanged: if (!onScreen) check()
    Component.onDestruction: if (!claim && (MediaPrefs.playing === url || MediaPrefs.playing === "paused:" + url)) MediaPrefs.playing = ""
    // A free slot goes to the next video that is in view.
    Connections {
        target: MediaPrefs
        function onPlayingChanged() { if (MediaPrefs.playing === "" && player.seen && player.started) MediaPrefs.playing = player.url }
    }
    onUrlChanged: if (claim && started && url.length > 0) MediaPrefs.playing = url
    // (Whether you follow the host can be known after the URL.)
    onStartedChanged: if (claim && started && url.length > 0) MediaPrefs.playing = url
    onActiveChanged: {
        active ? media.play() : media.pause()
        // Throwaway test runs only: lets the autoplay checks see it.
        if (Qt.application.arguments.indexOf("--ephemeral") >= 0) console.info("video " + (active ? "playing" : "paused") + " " + url)
    }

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
                // Paused by you: it keeps the slot (nothing else starts) until
                // it leaves view.
                if (player.active) { MediaPrefs.playing = "paused:" + player.url } else { MediaPrefs.playing = player.url }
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
