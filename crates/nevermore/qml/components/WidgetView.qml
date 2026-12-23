import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// One widget column's body.
Flickable {
    id: wv
    // A plain Flickable, not a ScrollView: a ScrollView keeps sideways
    // wheel and touchpad scrolling, so the deck couldn't scroll over it.
    flickableDirection: Flickable.VerticalFlick
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}
    readonly property real availableWidth: width
    contentHeight: pageBody.y + pageBody.implicitHeight + 10
    property string kind: ""
    signal linkActivated(string link)
    clip: true
    contentWidth: availableWidth

    Widget { id: widget; Component.onCompleted: load(wv.kind) }
    // Your week's lines: one per count, in the skin's colours.
    readonly property var weekSeries: [
        { key: "notes", label: "posts", color: Skin.accent },
        { key: "replies", label: "replies", color: Skin.text },
        { key: "reactions", label: "reactions", color: Skin.danger },
        { key: "reposts", label: "reposts", color: Skin.live },
        { key: "zaps", label: "zaps", color: Skin.warn }
    ]
    property var weekHidden: []
    readonly property var d: JSON.parse(widget.dataJson || (wv.kind === "stats" || wv.kind === "trending" || wv.kind === "summary" ? "{}" : "[]"))

    /// A start time: "Today 7:00 PM", "Tomorrow 7:00 PM", "Sat 7:00 PM",
    /// or "Starting now" when it's due.
    function when(t) {
        const d = new Date(t * 1000), now = new Date()
        if (t <= Date.now() / 1000) return "Starting now"
        const time = d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
        const days = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - new Date(now.getFullYear(), now.getMonth(), now.getDate())) / 86400000)
        return (days === 0 ? "Today" : days === 1 ? "Tomorrow" : d.toLocaleDateString(Qt.locale(), "ddd")) + " " + time
    }
    function ago(t) {
        const s = Date.now() / 1000 - t
        return s < 3600 ? Math.max(1, Math.round(s / 60)) + "m ago" : s < 86400 ? Math.round(s / 3600) + "h ago" : Math.round(s / 86400) + "d ago"
    }

    component Muted: Text {
        Layout.fillWidth: true
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 12
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
    }
    component Row2: Rectangle {
        id: r
        property alias content: inner.data
        readonly property bool hovered: hov.hovered
        signal tapped()
        Layout.fillWidth: true
        implicitHeight: inner.implicitHeight + 16
        color: hov.hovered ? Skin.surfaceRaised : "transparent"
        radius: Skin.radius / 3
        HoverHandler { id: hov; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: r.tapped() }
        RowLayout { id: inner; x: 8; y: 8; width: parent.width - 16; spacing: 10 }
    }

    // A note: author, text, link preview and media; click for its thread.
    // Media and previews load by themselves only for people you follow.
    component NoteRow: Row2 {
        id: tn
        property var note: ({})
        property string byline: tn.note.by ? tn.note.by.name : ""
        onTapped: wv.linkActivated("thread:" + tn.note.id)
        content: [
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Avatar { size: 24; url: tn.note.by ? tn.note.by.picture : ""; shape: tn.note.by ? tn.note.by.shape : ""; name: tn.note.by ? tn.note.by.name : ""
                        allowed: !!tn.note.trusted || MediaPrefs.strangerMedia }
                    Muted { Layout.fillWidth: true; text: tn.byline; elide: Text.ElideRight; maximumLineCount: 1 }
                }
                Text { Layout.fillWidth: true; visible: text.length > 0; text: tn.note.text || ""; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 4; elide: Text.ElideRight
                    color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1 }
                LinkCard {
                    Layout.fillWidth: true
                    Layout.topMargin: 2
                    visible: (tn.note.link || "").length > 0 && available
                    url: tn.note.link || ""
                    onOpenHere: (link) => wv.linkActivated(link)
                    trusted: !!tn.note.trusted
                }
                MediaStrip {
                    Layout.fillWidth: true
                    Layout.topMargin: 2
                    images: tn.note.images || []
                    videos: tn.note.videos || []
                    autoload: !!tn.note.trusted
                    author: tn.note.by ? tn.note.by.pubkey : ""
                }
            }
        ]
    }

    ColumnLayout {
        id: pageBody
        width: wv.availableWidth - 24
        x: 12
        y: 10
        spacing: 6

        Muted {
            visible: widget.busy && widget.dataJson.length === 0
            text: wv.kind === "summary" ? "Asking Lenore…" : "Loading…"
        }
        Muted { visible: widget.error.length > 0; text: widget.error; color: Skin.dangerText }

        // People to follow.
        Repeater {
            model: wv.kind === "people" ? wv.d : []
            Row2 {
                id: pr
                required property var modelData
                onTapped: wv.linkActivated("profile:" + modelData.pubkey)
                content: [
                    Avatar { size: 36; url: modelData.picture; shape: modelData.shape; name: modelData.name; allowed: MediaPrefs.strangerMedia },
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Text { Layout.fillWidth: true; text: modelData.name; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1; font.weight: Font.DemiBold }
                        Muted { Layout.fillWidth: true; text: "Followed by " + modelData.followed_by + " you follow" }
                    },
                    // Close: shown on hover (or keyboard focus); they're never suggested again.
                    IconButton {
                        id: hideBtn
                        implicitWidth: 28
                        implicitHeight: 28
                        iconPath: Icons.close
                        label: "Don't suggest " + pr.modelData.name
                        opacity: pr.hovered || hideBtn.visualFocus ? 1 : 0
                        onClicked: widget.dismiss(pr.modelData.pubkey)
                    }
                ]
            }
        }
        Muted { visible: wv.kind === "people" && !widget.busy && wv.d.length === 0; text: "No suggestions yet. They come from who the people you follow follow." }

        // Live now.
        Repeater {
            model: wv.kind === "live" ? wv.d.filter(l => !l.planned) : []
            Row2 {
                required property var modelData
                onTapped: wv.linkActivated("live:" + modelData.address)
                content: [
                    Avatar { size: 36; url: modelData.host.picture; shape: modelData.host.shape; name: modelData.host.name; allowed: !!modelData.host.followed || MediaPrefs.strangerMedia },
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Text { Layout.fillWidth: true; text: modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1; font.weight: Font.DemiBold }
                        Muted { Layout.fillWidth: true; text: (modelData.room ? "🎙 Room · " : "🔴 Live · ") + modelData.host.name + (modelData.unconfirmed ? " (unconfirmed)" : "") + (modelData.viewers > 0 ? " · " + modelData.viewers + " watching" : "") }
                    }
                ]
            }
        }
        Muted { visible: wv.kind === "live" && !widget.busy && wv.d.filter(l => !l.planned).length === 0; text: "Nobody in your network is live right now." }
        // Coming up this week, soonest first.
        Text {
            visible: wv.kind === "live" && wv.d.some(l => l.planned)
            Layout.topMargin: 10
            text: "Upcoming"
            textFormat: Text.PlainText
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12; font.weight: Font.DemiBold
            font.capitalization: Font.AllUppercase; font.letterSpacing: 0.6
        }
        Repeater {
            model: wv.kind === "live" ? wv.d.filter(l => l.planned) : []
            Row2 {
                required property var modelData
                onTapped: wv.linkActivated("live:" + modelData.address)
                content: [
                    Avatar { size: 36; url: modelData.host.picture; shape: modelData.host.shape; name: modelData.host.name; allowed: !!modelData.host.followed || MediaPrefs.strangerMedia },
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Text { Layout.fillWidth: true; text: modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1; font.weight: Font.DemiBold }
                        Muted { Layout.fillWidth: true; text: "🗓 " + wv.when(modelData.starts) + " · " + (modelData.room ? "Room · " : "Stream · ") + modelData.host.name + (modelData.unconfirmed ? " (unconfirmed)" : "") }
                    }
                ]
            }
        }

        // Your week: the totals (each also a key for its line below; tap
        // one to hide or show its line), then the week day by day.
        GridLayout {
            visible: wv.kind === "stats" && wv.d.notes !== undefined
            Layout.fillWidth: true
            columns: 3
            rowSpacing: 12
            columnSpacing: 8
            Repeater {
                model: wv.kind === "stats" ? wv.weekSeries.concat([{ key: "sats", label: "sats", color: "" }]) : []
                ColumnLayout {
                    id: tile
                    required property var modelData
                    readonly property bool charted: modelData.color !== ""
                    readonly property bool off: wv.weekHidden.indexOf(modelData.key) >= 0
                    Layout.fillWidth: true
                    spacing: 0
                    opacity: tile.off ? 0.45 : 1
                    Text { textFormat: Text.PlainText; text: (wv.d[tile.modelData.key] || 0).toLocaleString(Qt.locale(), "f", 0); color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 24; font.weight: Skin.titleWeight }
                    RowLayout {
                        spacing: 5
                        Rectangle { visible: tile.charted; width: 8; height: 8; radius: 4; color: tile.charted ? tile.modelData.color : "transparent" }
                        Muted { text: tile.modelData.label }
                    }
                    HoverHandler { enabled: tile.charted; cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        enabled: tile.charted
                        onTapped: wv.weekHidden = tile.off ? wv.weekHidden.filter(k => k !== tile.modelData.key)
                                                           : wv.weekHidden.concat([tile.modelData.key])
                    }
                    Accessible.role: tile.charted ? Accessible.CheckBox : Accessible.StaticText
                    Accessible.name: tile.modelData.label + (tile.charted ? (tile.off ? ", line hidden" : ", line shown") : "")
                }
            }
        }
        WeekChart {
            visible: wv.kind === "stats" && (wv.d.days || []).length > 0
            Layout.fillWidth: true
            Layout.topMargin: 6
            days: wv.d.days || []
            series: wv.weekSeries
            hidden: wv.weekHidden
        }
        Muted { visible: wv.kind === "stats" && !!wv.d.best; Layout.topMargin: 8; text: "Your most popular post this week:" }
        Row2 {
            visible: wv.kind === "stats" && !!wv.d.best
            onTapped: wv.linkActivated("thread:" + wv.d.best.id)
            content: [ Text { Layout.fillWidth: true; text: wv.d.best ? wv.d.best.text : ""; textFormat: Text.PlainText; wrapMode: Text.Wrap
                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1 } ]
        }

        // Trending.
        Flow {
            visible: wv.kind === "trending" && (wv.d.hashtags || []).length > 0
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: wv.kind === "trending" ? (wv.d.hashtags || []) : []
                Chip {
                    required property var modelData
                    text: "#" + modelData[0] + "  " + modelData[1]
                    onClicked: wv.linkActivated("hashtag:" + modelData[0])
                }
            }
        }
        Repeater {
            model: wv.kind === "trending" ? (wv.d.notes || []) : []
            NoteRow {
                required property var modelData
                note: modelData
                byline: modelData.by.name + " · passed around by " + modelData.count + " you follow"
            }
        }
        Muted { visible: wv.kind === "trending" && !widget.busy && (wv.d.hashtags || []).length === 0 && (wv.d.notes || []).length === 0
            text: "Nothing stands out yet. Trending fills in as your columns load notes from people you follow." }

        // Read later.
        Repeater {
            model: wv.kind === "readlater" ? wv.d : []
            Row2 {
                required property var modelData
                onTapped: wv.linkActivated("article:" + modelData.id)
                content: [
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { Layout.fillWidth: true; text: modelData.title; textFormat: Text.PlainText; wrapMode: Text.Wrap
                            color: Skin.text; font.family: Skin.displayFont; font.pixelSize: Skin.bodySize + 1; font.weight: Skin.titleWeight }
                        Muted { Layout.fillWidth: true; text: modelData.by.name + " · " + modelData.minutes + " min read" }
                        Muted { Layout.fillWidth: true; visible: text.length > 0; text: modelData.summary; maximumLineCount: 3; elide: Text.ElideRight }
                    }
                ]
            }
        }
        Muted { visible: wv.kind === "readlater" && !widget.busy && wv.d.length === 0; text: "Bookmark an article and it shows up here." }

        // Saved searches.
        Repeater {
            model: wv.kind === "searches" ? wv.d : []
            Row2 {
                required property var modelData
                onTapped: wv.linkActivated("search:" + modelData.query)
                content: [
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { Layout.fillWidth: true; text: "“" + modelData.query + "”"; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize; font.weight: Font.DemiBold }
                        Muted { Layout.fillWidth: true
                            text: (modelData.today === 0 ? "Nothing new today" : modelData.today + " new today") + ", in “" + modelData.column + "”" }
                        Muted { Layout.fillWidth: true; visible: !!modelData.newest; maximumLineCount: 2; elide: Text.ElideRight; opacity: 0.85
                            text: modelData.newest ? modelData.newest.by.name + ": " + modelData.newest.text : "" }
                    }
                ]
            }
        }
        Muted { visible: wv.kind === "searches" && !widget.busy && wv.d.length === 0
            text: "Search for something and keep the results as a column: it shows up here with what's new." }

        // Summary.
        Text {
            visible: wv.kind === "summary" && (wv.d.html || "").length > 0
            Layout.fillWidth: true
            textFormat: Text.RichText
            wrapMode: Text.Wrap
            text: (wv.d.html || "").split("#010203").join(Skin.link.toString())
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
            onLinkActivated: (link) => wv.linkActivated(link)
        }
        Muted { visible: wv.kind === "summary" && (wv.d.notes || []).length > 0; Layout.topMargin: 6; text: "Notes mentioned" }
        Repeater {
            model: wv.kind === "summary" ? (wv.d.notes || []) : []
            NoteRow {
                required property var modelData
                note: modelData
            }
        }
        Muted { visible: wv.kind === "summary" && (wv.d.at || 0) > 0; text: "Summarized " + wv.ago(wv.d.at) + " by Lenore." }
        Muted { visible: wv.kind === "summary" && !widget.busy && !(wv.d.at > 0)
            text: "Lenore reads the last 12 hours from people you follow and sums it up. Lenore only reads; nothing gets posted." }

        Button {
            id: refresh
            Layout.topMargin: 8
            text: widget.busy ? "Working…" : wv.kind === "summary" ? (wv.d.at > 0 ? "Summarize again" : "Summarize") : "Refresh"
            enabled: !widget.busy
            onClicked: widget.refresh()
            contentItem: Text { textFormat: Text.PlainText; text: refresh.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
            background: Rectangle { color: "transparent"; border.width: refresh.visualFocus ? 2 : 0; border.color: Skin.link }
        }
        Item { Layout.preferredHeight: 12 }
    }
}
