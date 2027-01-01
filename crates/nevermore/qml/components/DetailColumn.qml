import QtQuick
import QtQuick.Layouts
import QtCore
import app.nevermore

// The slide-out column for profiles, threads and hashtags opened from links.
// Keeps a back stack; Escape or × closes it.
Item {
    id: detail
    property var stack: []
    property var lastTabs: ({})
    readonly property string current: stack.length > 0 ? stack[stack.length - 1] : ""
    signal replyRequested(var note)
    signal linkActivated(string link)

    visible: stack.length > 0
    implicitWidth: !visible ? 0 : wideLive ? liveWidth : narrow

    // The newest stream or room in the stack stays alive below whatever is
    // opened over it (a profile from the chat), so Back returns to it still
    // playing, not reloaded.
    readonly property string liveSpec: {
        for (let i = stack.length - 1; i >= 0; i--) if (stack[i].startsWith("live:")) return stack[i]
        return ""
    }
    // A stream on top is always the newest one in the stack.
    readonly property bool showingLive: current.startsWith("live:")
    /// How big a stream or room is (remembered): 0 a column, 1 wide (the
    /// deck stays beside it, in what room is left), 2 the whole window
    /// (the window lays the deck aside). `wide` is the width you last
    /// dragged it to.
    property Settings livePrefs: Settings { category: "live"; property int size: 0; property real wide: 3 * detail.step }
    /// This column as it usually is, and one deck column (what dragging snaps to).
    readonly property int narrow: 420
    readonly property int step: 380
    /// The width the deck and this column share (the window sets it).
    property real room: 0
    /// The widest a wide stream gets: one deck column always stays in view.
    readonly property real widest: room - step
    /// A window too small to hold a wide stream and a column goes from a column straight to full.
    readonly property bool fitsWide: widest >= narrow + step / 2
    readonly property int liveSize: !showingLive ? 0 : (livePrefs.size === 1 && !fitsWide) ? 2 : livePrefs.size
    readonly property bool theatre: liveSize === 2
    readonly property bool wideLive: liveSize === 1
    readonly property real liveWidth: Math.max(narrow, Math.min(livePrefs.wide, widest))
    /// The chat sits beside the stage once there's room for both.
    readonly property bool besideChat: theatre || (wideLive && liveWidth >= 2.4 * step)
    /// The button and "t": a column, wide, the whole window, and round again.
    function toggleTheatre() { livePrefs.size = liveSize === 0 ? (fitsWide ? 1 : 2) : liveSize === 1 ? 2 : 0 }
    /// Escape: one size down.
    function smaller() { livePrefs.size = liveSize === 2 && fitsWide ? 1 : 0 }
    /// Dragged to this width: whole columns pull it to them.
    function dragTo(w) {
        const near = Math.round(w / step) * step
        if (Math.abs(w - near) < 28) w = near
        w = Math.min(w, widest)
        if (w < narrow + 40) { livePrefs.size = 0; return }
        livePrefs.wide = w
        livePrefs.size = 1
    }

    function open(link) {
        // Lenore has its own column, beside this one.
        if (link === "assistant" || link.startsWith("assistant:")) { detail.linkActivated(link); return }
        // "profile:<hex>/<tab>" opens that profile on that tab.
        const m = /^profile:([0-9a-f]{64})\/([a-z]+)$/.exec(link)
        if (m) { const t = lastTabs; t[m[1]] = m[2]; lastTabs = t; link = "profile:" + m[1] }
        // Specs from the app itself pass straight through; links get resolved.
        const spec = (link.startsWith("profile:") || link.startsWith("thread:") || link.startsWith("article:") || link.startsWith("dm:") || link.startsWith("live:") || link === "bookmarks" || link === "messages" || link === "notifications" || link === "drafts") ? link : Nav.resolve(link)
        // A web page (or an njump one with nothing Nevermore can show).
        if (/^https?:/i.test(link) && (spec.length === 0 || spec === "unsupported")) { Qt.openUrlExternally(link); return }
        if (spec === "secret") {
            Actions.notify("That link is a secret key. Never share it, and treat that key as compromised.")
            return
        }
        if (spec === "unsupported") {
            Actions.notify("Nevermore can't open that kind of post yet.")
            return
        }
        if (spec.length === 0 || spec === current) return
        if (spec !== link && spec.startsWith("thread:")) Nav.fetch(link)
        stack = stack.concat([spec])
    }
    function back() { stack = stack.slice(0, -1) }
    function close() { stack = [] }

    function titleFor(spec) {
        if (spec.startsWith("profile:")) return "Profile"
        if (spec.startsWith("thread:")) return "Thread"
        if (spec.startsWith("article:")) return "Article"
        if (spec === "messages") return "Messages"
        if (spec.startsWith("live:30312:")) return "Audio room"
        if (spec.startsWith("live:")) return "Live"
        if (spec.startsWith("dm:")) return "Conversation"
        if (spec.startsWith("hashtag:")) return "#" + spec.slice(8)
        if (spec.startsWith("search:")) return "Search: " + spec.slice(7)
        if (spec === "bookmarks") return "Bookmarks"
        if (spec === "drafts") return "Drafts"
        if (spec === "notifications") return "Notifications"
        return ""
    }

    // Recreated for each spec so every view gets a fresh timeline.
    Loader {
        id: view
        anchors.fill: parent
        active: detail.current.length > 0 && !detail.current.startsWith("live:")
        sourceComponent: Component {
            DeckColumn {
                id: col
                readonly property string spec: detail.current
                readonly property bool isProfile: spec.startsWith("profile:")
                readonly property string pubkey: isProfile ? spec.slice(8) : ""
                // Profiles open on the tab you last used for that person
                // (remembered for this session only).
                property string tab: isProfile ? (detail.lastTabs[pubkey] || (Window.window && Window.window.arg ? Window.window.arg("tab") : "") || "notes") : ""
                readonly property bool isArticle: spec.startsWith("article:")
                readonly property bool isMessages: spec === "messages" || spec.startsWith("dm:")
                readonly property bool isDrafts: spec === "drafts"
                readonly property bool feedTab: !isArticle && !isMessages && !isDrafts && (!isProfile || ["following", "followers", "about"].indexOf(tab) < 0)
                /// The Media tab: a grid of picture posts instead of a list.
                readonly property bool isGallery: isProfile && tab === "media"
                property var timeline: null
                function reopen() {
                    if (timeline) timeline.destroy()
                    timeline = null
                    if (!feedTab) return
                    timeline = timelineComponent.createObject(col)
                    timeline.open(isProfile ? spec + "/" + tab : spec)
                }
                Component.onCompleted: reopen()
                onTabChanged: { if (isProfile) { const m = detail.lastTabs; m[pubkey] = tab; detail.lastTabs = m } reopen() }
                Component { id: timelineComponent; Timeline {} }

                title: detail.titleFor(spec)
                notices: spec === "notifications"
                onLooked: if (timeline) { timeline.looked(); Actions.checkNotifications() }
                active: true
                focusId: spec.startsWith("thread:") ? spec.slice(7) : ""
                model: isGallery ? null : timeline
                banner: isProfile ? profileBanner : null
                body: isDrafts ? draftsBody : spec === "messages" ? messagesBody : spec.startsWith("dm:") ? conversationBody : isArticle ? articleBody : isGallery ? galleryBody : (!isProfile || feedTab ? null : (tab === "about" ? aboutBody : peopleBody))
                titleActions: actionsRow
                onReplyRequested: (note) => detail.replyRequested(note)
                onLinkActivated: (link) => detail.linkActivated(link)

                Component {
                    id: profileBanner
                    ProfileHeader {
                        id: header
                        width: col.width
                        pubkey: col.pubkey
                        tab: col.tab
                        onTabSelected: (key) => col.tab = key
                        onOpenProfile: (hex) => detail.open("profile:" + hex)
                        onOpenLink: (link) => detail.open(link)
                        Component.onCompleted: col.profileObject = header.profileObject
                    }
                }
                property var profileObject: null
                Component {
                    id: galleryBody
                    PictureGrid {
                        feed: col.timeline
                        profile: col.profileObject
                        onScrolledChanged: col.bodyScrolled = scrolled
                        Component.onDestruction: col.bodyScrolled = false
                        onOpenPost: (id) => detail.open("thread:" + id)
                    }
                }
                Component {
                    id: peopleBody
                    PeopleList {
                        profile: col.profileObject
                        which: col.tab
                        onOpenProfile: (hex) => detail.open("profile:" + hex)
                    }
                }
                Component {
                    id: draftsBody
                    DraftList {
                        Component.onCompleted: NoteDrafts.fetchRemote()
                        onPicked: (d) => { if (Window.window && Window.window.openNoteDraft) Window.window.openNoteDraft(d) }
                    }
                }
                Component {
                    id: messagesBody
                    MessagesView { onOpenConversation: (id) => detail.open("dm:" + id) }
                }
                Component {
                    id: conversationBody
                    ConversationView {
                        conversation: col.spec.slice(3)
                        onLinkActivated: (link) => detail.open(link)

                    }
                }
                Component {
                    id: articleBody
                    ArticleView {
                        spec: col.spec.slice(8)
                        onLinkActivated: (link) => detail.open(link)
                        onReplyRequested: (note) => detail.replyRequested(note)
                    }
                }
                Component {
                    id: aboutBody
                    ProfileAbout {
                        profile: col.profileObject
                        onOpenProfile: (hex) => detail.open("profile:" + hex)
                    }
                }
                Component {
                    id: actionsRow
                    Row {
                        spacing: 2
                        IconButton { visible: detail.stack.length > 1; iconPath: "M15 18l-6-6 6-6"; label: "Back"; onClicked: detail.back() }
                        IconButton { iconPath: Icons.close; label: "Close"; onClicked: detail.close() }
                    }
                }
            }
        }
    }
    // Reload when the spec changes (Loader keeps the item otherwise).
    onCurrentChanged: { view.active = false; view.active = current.length > 0 && !current.startsWith("live:") }

    // The stream or room: made once per stream and kept while it's anywhere
    // in the stack; shown when it's on top.
    Loader {
        id: liveHolder
        anchors.fill: parent
        active: detail.liveSpec.length > 0
        visible: detail.showingLive
        sourceComponent: Component {
            DeckColumn {
                readonly property string spec: detail.liveSpec
                title: spec.startsWith("live:30312:") ? "Audio room" : "Live"
                active: true
                model: null
                body: Component {
                    LiveView { spec: detail.liveSpec.slice(5); wide: detail.besideChat; onLinkActivated: (link) => detail.open(link) }
                }
                titleActions: Component {
                    Row {
                        spacing: 2
                        IconButton {
                            iconPath: detail.theatre ? "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" : "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"
                            label: detail.theatre ? "Back to a column (t)" : detail.wideLive ? "Fill the window (t)" : detail.fitsWide ? "Wider, beside your columns (t)" : "Fill the window (t)"
                            onClicked: detail.toggleTheatre()
                        }
                        IconButton { visible: detail.stack.length > 1; iconPath: "M15 18l-6-6 6-6"; label: "Back"; onClicked: detail.back() }
                        IconButton { iconPath: Icons.close; label: "Close"; onClicked: detail.close() }
                    }
                }
            }
        }
    }
    // A different stream replaces the one kept alive.
    onLiveSpecChanged: { liveHolder.active = false; liveHolder.active = liveSpec.length > 0 }

    // The left edge of a stream drags: as wide as you like, beside your columns.
    MouseArea {
        id: grip
        visible: detail.showingLive && !detail.theatre && detail.fitsWide
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom; leftMargin: -3 }
        width: 8
        z: 10
        hoverEnabled: true
        cursorShape: Qt.SizeHorCursor
        preventStealing: true
        property real from: 0
        property real was: 0
        // (Measured against the window: the edge moves as it's dragged.)
        onPressed: (m) => { from = mapToItem(null, m.x, 0).x; was = detail.width }
        onPositionChanged: (m) => { if (pressed) detail.dragTo(was - (mapToItem(null, m.x, 0).x - from)) }
        Accessible.role: Accessible.Splitter
        Accessible.name: "Drag to make the stream wider or narrower"
        Rectangle {
            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; bottom: parent.bottom }
            width: 2
            color: Skin.accent
            opacity: grip.pressed ? 0.9 : grip.containsMouse ? 0.5 : 0
        }
    }

    Shortcut { sequence: "t"; enabled: detail.showingLive; onActivated: detail.toggleTheatre() }
    // Escape makes a stream one size smaller first, then goes back.
    Shortcut { sequence: "Escape"; enabled: detail.visible && !(Window.window && Window.window.videoFullscreen); onActivated: { if (detail.liveSize > 0) detail.smaller(); else detail.back() } }
}
