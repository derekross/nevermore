import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtMultimedia
import app.nevermore

// Cards for kinds beyond notes (built in Rust: kinds.rs). All text is plain;
// images obey the media rules (load by themselves only from people you follow).
ColumnLayout {
    id: kc
    property var info: ({})
    property string eventId: ""
    property string author: ""
    property bool autoload: false
    property bool onScreen: true
    signal open(string link)
    spacing: 6
    readonly property string type: info.type || ""
    readonly property bool allowed: autoload || MediaPrefs.strangerMedia

    readonly property var labels: ({ picture: "Picture", video: "Video", highlight: "Highlight", poll: "Poll",
        calendar: "Event", listing: "For sale", repo: "Git repository", issue: "Issue", patch: "Patch",
        app: "App", site: "Website", emoji: "Emoji set", live: "Live stream", room: "Audio room",
        people: "People", theme: "Theme", voice: "Voice note", vouch: "Vouch request" })

    function fmtTime(t, tz) {
        const d = new Date(t * 1000)
        return d.toLocaleString(Qt.locale(), Locale.ShortFormat) + (tz ? " (" + tz + ")" : "")
    }

    // The card's frame: a hairline box with a kind label (pictures and
    // video skip it: the media is the card).
    Rectangle {
        Layout.fillWidth: true
        visible: kc.type !== "picture" && kc.type !== "video" && kc.type !== "highlight" && kc.type !== "article"
        implicitHeight: inner.implicitHeight + 24
        color: Skin.inset
        radius: Skin.pill > 0 ? 14 : Skin.radius / 3
        border.width: 1
        border.color: Skin.line

        ColumnLayout {
            id: inner
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                // Small square image beside the title (apps, listings, streams).
                Rectangle {
                    visible: (kc.info.image || "").length > 0 && kc.type !== "calendar" && kc.type !== "article"
                    Layout.preferredWidth: 56
                    Layout.preferredHeight: 56
                    radius: Skin.pill > 0 ? 12 : 2
                    color: Skin.surfaceRaised
                    clip: true
                    Image {
                        anchors.fill: parent
                        source: kc.allowed && kc.onScreen && kc.type !== "article" ? (kc.info.image || "") : ""
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        sourceSize.width: 112
                    }
                    Text { textFormat: Text.PlainText; anchors.centerIn: parent; visible: !kc.allowed; text: "🖼"; color: Skin.textMuted }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text {
                        textFormat: Text.PlainText
                        text: kc.labels[kc.type] || ""
                        color: Skin.accent
                        font.family: Skin.bodyFont
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: kc.info.title || ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        maximumLineCount: 3
                        elide: Text.ElideRight
                        color: Skin.text
                        font.family: Skin.displayFont
                        font.pixelSize: Skin.bodySize + 1
                        font.weight: Font.DemiBold
                    }
                }
            }
            Text {
                Layout.fillWidth: true
                visible: text.length > 0
                text: kc.info.summary || ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 6
                elide: Text.ElideRight
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
            // Timed calendar events.
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                visible: !!kc.info.start
                text: kc.info.start ? "📅 " + kc.fmtTime(kc.info.start, kc.info.tz) + (kc.info.end ? " – " + kc.fmtTime(kc.info.end, "") : "") : ""
                color: Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
            Repeater {
                model: kc.info.meta || []
                Text {
                    required property string modelData
                    Layout.fillWidth: true
                    text: modelData
                    textFormat: Text.PlainText
                    wrapMode: modelData.startsWith("git clone") ? Text.NoWrap : Text.Wrap
                    elide: Text.ElideRight
                    color: modelData.startsWith("🔴") ? Skin.dangerText : Skin.textMuted
                    font.family: modelData.startsWith("git clone") ? "monospace" : Skin.bodyFont
                    font.pixelSize: Skin.bodySize - 2
                }
            }
            // Voice note: play button, waveform, length.
            Loader {
                Layout.fillWidth: true
                active: kc.type === "voice"
                visible: active
                sourceComponent: voiceView
            }
            // Calendar: going / maybe / can't, with counts.
            Loader {
                Layout.fillWidth: true
                active: kc.type === "calendar" && kc.eventId.length > 0
                visible: active
                sourceComponent: rsvpView
            }
            // Poll: options with results; click to vote.
            Loader {
                Layout.fillWidth: true
                active: kc.type === "poll"
                visible: active
                sourceComponent: pollView
            }
            // Emoji set: a grid of the emoji (images, so the media rule applies).
            Flow {
                Layout.fillWidth: true
                visible: (kc.info.emojis || []).length > 0
                spacing: 6
                Repeater {
                    model: kc.info.emojis || []
                    Rectangle {
                        required property var modelData
                        width: 32; height: 32; radius: 6
                        color: Skin.surfaceRaised
                        Image {
                            anchors.fill: parent; anchors.margins: 3
                            source: kc.allowed && kc.onScreen ? modelData.url : ""
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                            sourceSize.width: 64
                        }
                        Text { textFormat: Text.PlainText; anchors.centerIn: parent; visible: !kc.allowed; text: ":"; color: Skin.textMuted }
                        ToolTip.visible: emojiHover.hovered
                        ToolTip.text: ":" + modelData.code + ":"
                        HoverHandler { id: emojiHover }
                    }
                }
            }
            // Theme: its three colors.
            Row {
                visible: (kc.info.swatches || []).length > 0
                spacing: 6
                Repeater {
                    model: kc.info.swatches || []
                    Rectangle { required property string modelData; width: 40; height: 24; radius: 4; color: modelData; border.width: 1; border.color: Skin.line }
                }
            }
            Flow {
                Layout.fillWidth: true
                visible: (kc.info.links || []).length > 0
                spacing: 8
                Repeater {
                    model: kc.info.links || []
                    Button {
                        id: lb
                        required property var modelData
                        text: modelData.label
                        onClicked: kc.open(modelData.url)
                        ToolTip.visible: hovered
                        ToolTip.text: modelData.url
                        contentItem: Text { textFormat: Text.PlainText; text: lb.text + "  ↗"; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
                        background: Rectangle { implicitHeight: 28; color: "transparent"; radius: Skin.pill > 0 ? 14 : 0
                            border.width: lb.visualFocus ? 2 : 1; border.color: lb.visualFocus ? Skin.link : Skin.line }
                    }
                }
            }
        }
    }

    Loader {
        Layout.fillWidth: true
        active: kc.type === "article"
        visible: active
        sourceComponent: ArticleCard {
            at: kc.eventId
            title: kc.info.title || ""
            summary: kc.info.summary || ""
            image: kc.info.image || ""
            allowed: kc.allowed
            onScreen: kc.onScreen
            onOpen: (spec) => kc.open(spec)
        }
    }

    // Pictures and video: the caption (media come through the strip).
    Text {
        Layout.fillWidth: true
        visible: (kc.type === "picture" || kc.type === "video") && text.length > 0
        text: [kc.info.title || "", kc.info.summary || ""].filter(s => s.length > 0).join("\n")
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Skin.text
        font.family: Skin.bodyFont
        font.pixelSize: Skin.bodySize
    }
    Text {
        textFormat: Text.PlainText
        visible: kc.type === "video" && (kc.info.meta || []).length > 0
        text: (kc.info.meta || []).join("  ·  ")
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: Skin.bodySize - 2
    }

    // Highlight: the quoted passage with an accent bar, then the comment.
    RowLayout {
        Layout.fillWidth: true
        visible: kc.type === "highlight"
        spacing: 10
        Rectangle { Layout.fillHeight: true; Layout.preferredWidth: 3; radius: 1.5; color: Skin.accent }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 4
            Text {
                Layout.fillWidth: true
                text: kc.info.quote || ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.bodySize + 1
                font.italic: true
                lineHeight: 1.2
            }
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                visible: text.length > 0
                text: kc.info.source || ""
                elide: Text.ElideMiddle
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 11
            }
        }
    }
    Text {
        Layout.fillWidth: true
        visible: kc.type === "highlight" && text.length > 0
        text: kc.info.summary || ""
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Skin.text
        font.family: Skin.bodyFont
        font.pixelSize: Skin.bodySize
    }
    Button {
        id: hlOpen
        visible: kc.type === "highlight" && (kc.info.links || []).length > 0
        text: visible ? kc.info.links[0].label : ""
        onClicked: kc.open(kc.info.links[0].url)
        contentItem: Text { textFormat: Text.PlainText; text: hlOpen.text + "  ↗"; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
        background: Rectangle { color: "transparent"; border.width: hlOpen.visualFocus ? 2 : 0; border.color: Skin.link }
    }

    Component {
        id: voiceView
        RowLayout {
            id: vv
            spacing: 10
            readonly property string url: kc.info.audio || ""
            readonly property var bars: (kc.info.waveform && kc.info.waveform.length > 0) ? kc.info.waveform : Array(40).fill(30)
            // The audio loads only when you press play (its server sees your IP).
            property bool started: false
            // With the proxy set to "Everything" the player can't use it:
            // the audio isn't loaded here (its server would see your address).
            readonly property bool blocked: Session.proxyEverything && /^https?:/i.test(url)
            // A recycled card: the next voice note waits for its own press.
            Connections { target: kc; function onEventIdChanged() { vv.started = false } }
            readonly property bool active: started && MediaPrefs.playing === url
            readonly property real total: player.duration > 0 ? player.duration / 1000 : (kc.info.duration || 0)
            readonly property real progress: total > 0 ? (player.position / 1000) / total : 0
            MediaPlayer {
                id: player
                source: vv.started && !vv.blocked ? vv.url : ""
                audioOutput: AudioOutput {}
                onMediaStatusChanged: if (vv.active && mediaStatus === MediaPlayer.LoadedMedia) play()
                onPlaybackStateChanged: if (playbackState === MediaPlayer.StoppedState && vv.active && position > 0) MediaPrefs.playing = ""
            }
            onActiveChanged: if (!active && player.playbackState === MediaPlayer.PlayingState) player.pause()
            Button {
                id: playButton
                Layout.preferredWidth: 36
                Layout.preferredHeight: 36
                enabled: vv.url.length > 0
                Accessible.name: vv.blocked ? "Voice notes can't go through your proxy: open this one in your browser"
                    : player.playbackState === MediaPlayer.PlayingState ? "Pause voice note" : "Play voice note"
                ToolTip.visible: vv.blocked && hovered
                ToolTip.text: "Not played here: voice notes can't go through your proxy. Opens in your browser."
                onClicked: {
                    if (vv.blocked) { Qt.openUrlExternally(vv.url); return }
                    if (player.playbackState === MediaPlayer.PlayingState) { player.pause(); return }
                    MediaPrefs.playing = vv.url
                    if (!vv.started) vv.started = true
                    else player.play()
                }
                contentItem: Text {
                    textFormat: Text.PlainText; text: vv.blocked ? "↗" : player.playbackState === MediaPlayer.PlayingState ? "❚❚" : "▶"; color: Skin.onAccent
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; font.pixelSize: 13 }
                background: Rectangle { radius: 18; color: playButton.enabled ? Skin.accent : Skin.line
                    border.width: playButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                Row {
                    id: waveRow
                    anchors.fill: parent
                    spacing: 2
                    readonly property real barW: Math.max(1, (width - spacing * (vv.bars.length - 1)) / vv.bars.length)
                    Repeater {
                        model: vv.bars
                        Rectangle {
                            required property var modelData
                            required property int index
                            width: waveRow.barW
                            height: Math.max(3, waveRow.height * Math.min(100, modelData) / 100)
                            anchors.verticalCenter: parent.verticalCenter
                            radius: width / 2
                            color: (index + 0.5) / vv.bars.length <= vv.progress ? Skin.accent : Skin.textMuted
                            opacity: (index + 0.5) / vv.bars.length <= vv.progress ? 1 : 0.45
                        }
                    }
                }
                // Click the waveform to jump there.
                TapHandler {
                    enabled: vv.started && player.seekable
                    onTapped: (ev) => player.position = Math.floor(player.duration * ev.position.x / waveRow.width)
                }
            }
            Text {
                textFormat: Text.PlainText
                readonly property int secs: Math.round(player.position > 0 ? player.position / 1000 : vv.total)
                text: Math.floor(secs / 60) + ":" + String(secs % 60).padStart(2, "0")
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
        }
    }

    Component {
        id: rsvpView
        ColumnLayout {
            id: rv
            spacing: 4
            Rsvp { id: rsvp; Component.onCompleted: load(kc.eventId) }
            Connections { target: kc; function onEventIdChanged() { rsvp.load(kc.eventId) } }
            readonly property var c: JSON.parse(rsvp.countsJson || "{}")
            RowLayout {
                spacing: 6
                Repeater {
                    model: [
                        { status: "accepted", label: "Going", n: "accepted" },
                        { status: "tentative", label: "Maybe", n: "tentative" },
                        { status: "declined", label: "Can't go", n: "declined" }
                    ]
                    Button {
                        id: ans
                        required property var modelData
                        readonly property bool mine: rv.c.mine === modelData.status
                        readonly property int count: rv.c[modelData.n] || 0
                        text: (mine ? "✓ " : "") + modelData.label + (count > 0 ? "  " + count : "")
                        enabled: !rsvp.busy
                        onClicked: rsvp.answer(kc.eventId, modelData.status)
                        Accessible.name: modelData.label + ", " + count + (mine ? ", your answer" : "")
                        contentItem: Text {
                            textFormat: Text.PlainText; text: ans.text; color: ans.mine ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12
                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        background: Rectangle { implicitHeight: 30; implicitWidth: 74; radius: Skin.pill > 0 ? 15 : 2
                            color: ans.mine ? Skin.accent : "transparent"
                            border.width: ans.visualFocus ? 2 : 1; border.color: ans.mine ? Skin.accent : Skin.line }
                    }
                }
            }
            Text { textFormat: Text.PlainText; visible: rsvp.error.length > 0; text: rsvp.error; color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12 }
        }
    }
    Component {
        id: pollView
        ColumnLayout {
            id: pv
            spacing: 6
            Poll { id: poll; Component.onCompleted: load(kc.eventId) }
            readonly property var t: JSON.parse(poll.tallyJson || "{}")
            readonly property bool voted: (t.mine || []).length > 0
            readonly property bool closed: !!t.ended || (kc.info.ends && kc.info.ends < Date.now() / 1000)
            property var picked: []
            Connections { target: kc; function onEventIdChanged() { pv.picked = []; poll.load(kc.eventId) } }
            Repeater {
                model: kc.info.options || []
                Rectangle {
                    id: opt
                    required property var modelData
                    readonly property int n: (pv.t.counts || {})[modelData.id] || 0
                    readonly property real share: pv.t.voters > 0 ? n / pv.t.voters : 0
                    readonly property bool mine: (pv.t.mine || []).indexOf(modelData.id) >= 0
                    readonly property bool chosen: pv.picked.indexOf(modelData.id) >= 0
                    Layout.fillWidth: true
                    implicitHeight: 34
                    radius: Skin.pill > 0 ? 17 : 2
                    color: "transparent"
                    border.width: chosen || mine ? 2 : 1
                    border.color: chosen || mine ? Skin.accent : Skin.line
                    clip: true
                    Rectangle {
                        visible: pv.voted || pv.closed
                        width: parent.width * opt.share; height: parent.height
                        radius: parent.radius
                        color: Qt.alpha(Skin.accent, 0.22)
                    }
                    Text {
                        anchors { left: parent.left; leftMargin: 12; right: pct.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        text: (opt.mine ? "✓ " : "") + opt.modelData.label
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Skin.text
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize - 1
                    }
                    Text {
                        textFormat: Text.PlainText
                        id: pct
                        visible: pv.voted || pv.closed
                        anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        text: Math.round(opt.share * 100) + "%"
                        color: Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: 12
                    }
                    TapHandler {
                        enabled: !pv.closed && !poll.busy
                        onTapped: {
                            if (kc.info.multi) {
                                const p = pv.picked.slice()
                                const i = p.indexOf(opt.modelData.id)
                                if (i >= 0) p.splice(i, 1); else p.push(opt.modelData.id)
                                pv.picked = p
                            } else {
                                pv.picked = [opt.modelData.id]
                                poll.vote(kc.eventId, opt.modelData.id)
                            }
                        }
                    }
                    HoverHandler { cursorShape: pv.closed ? Qt.ArrowCursor : Qt.PointingHandCursor }
                    Accessible.role: Accessible.Button
                    Accessible.name: "Vote " + opt.modelData.label
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Text {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    text: (pv.t.voters || 0) + ((pv.t.voters || 0) === 1 ? " vote" : " votes")
                          + (pv.closed ? "  ·  Ended" : kc.info.ends ? "  ·  Ends " + kc.fmtTime(kc.info.ends, "") : "")
                          + (kc.info.multi ? "  ·  Choose any" : "")
                          + (poll.error.length > 0 ? "  ·  " + poll.error : "")
                    color: poll.error.length > 0 ? Skin.dangerText : Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                    wrapMode: Text.Wrap
                }
                Button {
                    id: voteBtn
                    visible: !!kc.info.multi && !pv.closed
                    enabled: pv.picked.length > 0 && !poll.busy
                    text: poll.busy ? "Voting…" : "Vote"
                    onClicked: poll.vote(kc.eventId, pv.picked.join(","))
                    contentItem: Text {
                        textFormat: Text.PlainText; text: voteBtn.text; color: voteBtn.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 72; implicitHeight: 28; radius: Skin.pill > 0 ? 14 : 0
                        color: voteBtn.enabled ? Skin.accent : "transparent"; border.width: 1; border.color: Skin.line }
                }
            }
        }
    }
}
