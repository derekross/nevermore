import QtQuick
import QtQuick.Controls.Basic
import QtMultimedia
import app.nevermore

// Inline video. From people you follow it autoplays (muted at first) while on
// screen, and shows its first frame while it waits; from others nothing is
// loaded until a click, since loading it reveals your IP.
// Only one video plays at a time. Unmuting remembers "start with sound".
Rectangle {
    id: player
    property string url: ""
    property bool trusted: false
    property bool onScreen: true
    property bool started: trusted && MediaPrefs.autoplayVideos
    /// Take the playing slot when shown (a stream you opened on purpose).
    property bool claim: false
    // Live streams can use libmpv instead (Settings › Media), when this
    // build has it and no proxy is set.
    property bool preferMpv: false
    readonly property bool mpvMode: preferMpv && Actions.mpvAvailable && MediaPrefs.mpvLive
    property var mpvItem: null
    /// Full screen: the picture (not the player) moves to the top of the
    /// window and the window goes full screen; the playback isn't touched.
    property bool fullscreen: false
    property int windowedVisibility: Window.Windowed
    function setFullscreen(on) {
        const win = player.Window.window
        if (!win || on === fullscreen) return
        if (on) {
            windowedVisibility = win.visibility === Window.FullScreen ? Window.Windowed : win.visibility
            fullscreen = true
            win.videoFullscreen = true
            win.showFullScreen()
            stage.wake()
        } else {
            fullscreen = false
            win.videoFullscreen = false
            if (windowedVisibility === Window.Maximized) win.showMaximized(); else win.showNormal()
        }
    }
    function syncMpv() {
        if (!mpvMode) { if (mpvItem) { mpvItem.destroy(); mpvItem = null } return }
        if (!started) return
        if (!mpvItem) {
            mpvItem = Qt.createQmlObject("import app.nevermore.mpv\nMpvVideo { anchors.fill: parent }", mpvHost, "MpvVideo")
            if (!mpvItem) return
        }
        mpvItem.muted = MediaPrefs.videoMuted
        mpvItem.source = url
        mpvItem.paused = !active
        if (Qt.application.arguments.indexOf("--ephemeral") >= 0) console.info("mpv video " + (active ? "playing" : "paused") + " " + url)
    }
    onMpvModeChanged: syncMpv()
    Connections { target: MediaPrefs; enabled: player.mpvMode; function onVideoMutedChanged() { player.syncMpv() } }
    /// At least half of the video is actually in view (inside every
    /// scrolling area around it), not just its card being near the screen.
    property bool seen: false
    readonly property bool active: started && seen && !blocked && MediaPrefs.playing === url
    /// Width / height as the note states it (0: it doesn't), and as the video
    /// itself turns out to be, which wins.
    property real statedShape: 0
    property real ownShape: 0
    readonly property real shape: Math.max(0.4, Math.min(3, ownShape > 0 ? ownShape : statedShape > 0 ? statedShape : 16 / 9))
    /// The largest size in the video's own shape that fits, so there are no
    /// black bars beside a vertical one. (Never too narrow for the buttons.)
    function fitted(maxWidth, maxHeight) {
        const h = Math.min(maxWidth / shape, maxHeight)
        return Qt.size(Math.min(maxWidth, Math.max(240, h * shape)), h)
    }
    implicitHeight: 240
    color: "black"
    radius: Skin.radius / 3
    clip: true

    function hostOf(u) { const m = /^https?:\/\/([^\/]+)/.exec(u); return m ? m[1] : "an unknown server" }
    // With the proxy set to "Everything": the players can't use it, so a
    // video from the network isn't loaded at all (its server would see
    // your address).
    readonly property bool blocked: Session.proxyEverything && /^https?:/i.test(url)

    /// The first frame of a video that hasn't been played, only from people
    /// whose media loads by itself (Settings › Media). Fetched when its card
    /// first comes near the screen. Not for streams: a live one has no first
    /// frame, and would keep downloading.
    property bool near: false
    readonly property bool preview: trusted && near && !claim && !/\.m3u8([?#]|$)/i.test(url)
    readonly property bool hasFrame: output.sourceRect.width > 0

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
    onOnScreenChanged: { if (onScreen) near = true; else check() }
    Component.onCompleted: if (onScreen) near = true
    Component.onDestruction: {
        if (fullscreen) setFullscreen(false)
        if (!claim && (MediaPrefs.playing === url || MediaPrefs.playing === "paused:" + url)) MediaPrefs.playing = ""
    }
    // A free slot goes to the next video that is in view.
    Connections {
        target: MediaPrefs
        function onPlayingChanged() { if (MediaPrefs.playing === "" && player.seen && player.started) MediaPrefs.playing = player.url }
    }
    onUrlChanged: { ownShape = 0; if (claim && started && url.length > 0) MediaPrefs.playing = url }
    // (Whether you follow the host can be known after the URL.)
    onStartedChanged: { if (claim && started && url.length > 0) MediaPrefs.playing = url; syncMpv() }
    onActiveChanged: {
        if (mpvMode) syncMpv()
        else active ? media.play() : media.pause()
        // Throwaway test runs only: lets the autoplay checks see it.
        if (Qt.application.arguments.indexOf("--ephemeral") >= 0) console.info("video " + (active ? "playing" : "paused") + " " + url)
    }

    MediaPlayer {
        id: media
        source: (player.started || player.preview) && !player.mpvMode && !player.blocked ? player.url : ""
        loops: MediaPlayer.Infinite
        videoOutput: output
        audioOutput: AudioOutput { muted: MediaPrefs.videoMuted }
        // play() can run before the source is set: start once it's loaded.
        // One that isn't playing is paused at the start, which draws its
        // first frame (a stopped player draws nothing).
        onMediaStatusChanged: {
            if (mediaStatus !== MediaPlayer.LoadedMedia) return
            if (player.active) play()
            else if (player.preview) pause()
        }
    }
  // Everything you see; in full screen it covers the whole window.
  Item {
    id: stage
    parent: player.fullscreen && player.Window.window ? player.Window.window.contentItem : player
    x: 0; y: 0
    width: parent ? parent.width : 0
    height: parent ? parent.height : 0
    z: player.fullscreen ? 10000 : 0
    // Full screen: controls and pointer show when the mouse moves, then hide.
    property bool awake: true
    function wake() { awake = true; idle.restart() }
    Timer { id: idle; interval: 2200; onTriggered: stage.awake = !player.fullscreen }
    readonly property bool controlsShown: !player.fullscreen || awake
    Rectangle { anchors.fill: parent; color: "black"; visible: player.fullscreen }
    // Hover updates also come while the picture changes under a still
    // pointer: only a real move counts.
    property point lastPointer: Qt.point(-1, -1)
    HoverHandler {
        cursorShape: stage.controlsShown ? Qt.ArrowCursor : Qt.BlankCursor
        onPointChanged: {
            const p = point.scenePosition
            if (!player.fullscreen || (p.x === stage.lastPointer.x && p.y === stage.lastPointer.y)) return
            stage.lastPointer = Qt.point(p.x, p.y)
            stage.wake()
        }
    }
    TapHandler {
        enabled: player.started
        onDoubleTapped: player.setFullscreen(!player.fullscreen)
        onTapped: if (player.fullscreen) stage.wake()
    }
    Shortcut { sequences: ["Escape", "F11"]; enabled: player.fullscreen; onActivated: player.setFullscreen(false) }
    // Test hook (--ephemeral only): --tap=fullscreen plays and goes full screen.
    Timer {
        running: player.claim && player.Window.window && player.Window.window.arg && player.Window.window.arg("tap") === "fullscreen"
        interval: 1500
        onTriggered: { player.started = true; MediaPrefs.playing = player.url; player.setFullscreen(true) }
    }
    onVisibleChanged: if (!visible && player.fullscreen) player.setFullscreen(false)

    VideoOutput { id: output; anchors.fill: parent; fillMode: VideoOutput.PreserveAspectFit; visible: !player.mpvMode
        // (As displayed: a phone's upright video is often stored on its side.)
        onSourceRectChanged: if (sourceRect.width > 0 && sourceRect.height > 0) player.ownShape = sourceRect.width / sourceRect.height
    }
    // Where the mpv item goes (made on demand), under the buttons.
    Item { id: mpvHost; anchors.fill: parent; visible: player.mpvMode }
    Text {
        visible: player.mpvMode && player.mpvItem !== null && (player.mpvItem.buffering || player.mpvItem.error.length > 0)
        anchors.centerIn: parent
        textFormat: Text.PlainText
        text: player.mpvItem && player.mpvItem.error.length > 0 ? "Couldn't play: " + player.mpvItem.error : "Buffering…"
        color: "white"; font.family: Skin.bodyFont; font.pixelSize: 14
    }

    // Not started (someone you don't follow, or autoplay off): a play button.
    Button {
        id: playButton
        anchors.fill: parent
        visible: !player.started || player.blocked
        text: player.blocked ? "Not played: video can't go through your proxy.\nOpen " + player.hostOf(player.url) + " in your browser"
                             : "▶  Play video from " + player.hostOf(player.url)
        onClicked: {
            if (player.blocked) { Qt.openUrlExternally(player.url); return }
            player.started = true; MediaPrefs.playing = player.url
        }
        contentItem: Text {
            textFormat: Text.PlainText; text: playButton.text; color: "white"; font.family: Skin.bodyFont; font.pixelSize: 14
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideMiddle
            // Readable over any picture.
            Rectangle {
                z: -1; visible: player.hasFrame
                anchors.centerIn: parent
                width: Math.min(parent.width, parent.contentWidth + 28); height: parent.contentHeight + 16; radius: height / 2
                color: Qt.rgba(0, 0, 0, 0.6)
            }
        }
        background: Rectangle { color: player.hasFrame ? "transparent" : "#111"; border.width: playButton.visualFocus ? 2 : 0; border.color: Skin.link }
    }

    Row {
        visible: player.started && !player.blocked && stage.controlsShown
        anchors { right: parent.right; bottom: parent.bottom; margins: player.fullscreen ? 20 : 8 }
        spacing: 6
        Button {
            id: pauseButton
            text: player.active && (player.mpvMode ? (player.mpvItem !== null && !player.mpvItem.paused) : media.playbackState === MediaPlayer.PlayingState) ? "Pause" : "Play"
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
        Button {
            id: fullButton
            text: player.fullscreen ? "Exit full screen" : "Full screen"
            Accessible.name: text + " (double-click the video" + (player.fullscreen ? ", or Escape)" : ")")
            onClicked: player.setFullscreen(!player.fullscreen)
            contentItem: Text { textFormat: Text.PlainText; text: fullButton.text; color: "white"; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitWidth: player.fullscreen ? 120 : 88; implicitHeight: 28; radius: 14; color: Qt.rgba(0, 0, 0, 0.6) }
        }
    }
  }
}
