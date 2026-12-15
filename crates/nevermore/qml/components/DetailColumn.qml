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
    implicitWidth: visible ? 420 : 0

    // The newest stream or room in the stack stays alive below whatever is
    // opened over it (a profile from the chat), so Back returns to it still
    // playing, not reloaded.
    readonly property string liveSpec: {
        for (let i = stack.length - 1; i >= 0; i--) if (stack[i].startsWith("live:")) return stack[i]
        return ""
    }
    // A stream on top is always the newest one in the stack.
    readonly property bool showingLive: current.startsWith("live:")
    /// Theatre mode for streams and rooms (remembered); the window lays the
    /// deck aside while it's on.
    property Settings livePrefs: Settings { category: "live"; property bool theatre: false }
    readonly property bool theatre: showingLive && livePrefs.theatre
    function toggleTheatre() { livePrefs.theatre = !livePrefs.theatre }

    function open(link) {
        // Lenore has its own column, beside this one.
        if (link === "assistant" || link.startsWith("assistant:")) { detail.linkActivated(link); return }
        // "profile:<hex>/<tab>" opens that profile on that tab.
        const m = /^profile:([0-9a-f]{64})\/([a-z]+)$/.exec(link)
        if (m) { const t = lastTabs; t[m[1]] = m[2]; lastTabs = t; link = "profile:" + m[1] }
        // Specs from the app itself pass straight through; links get resolved.
        const spec = (link.startsWith("profile:") || link.startsWith("thread:") || link.startsWith("article:") || link.startsWith("dm:") || link.startsWith("live:") || link === "bookmarks" || link === "messages" || link === "notifications" || link === "drafts") ? link : Nav.resolve(link)
        if (spec === "secret") {
            Actions.notify("That link is a secret key. Never share it, and treat that key as compromised.")
            return
        }
        if (spec === "unsupported") {
            Actions.notify("Nevermore can't open that kind of post yet.")
            return
        }
        if (spec.length === 0 || spec === current) return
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
                active: true
                focusId: spec.startsWith("thread:") ? spec.slice(7) : ""
                model: timeline
                banner: isProfile ? profileBanner : null
                body: isDrafts ? draftsBody : spec === "messages" ? messagesBody : spec.startsWith("dm:") ? conversationBody : isArticle ? articleBody : (!isProfile || feedTab ? null : (tab === "about" ? aboutBody : peopleBody))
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
                    LiveView { spec: detail.liveSpec.slice(5); wide: detail.theatre; onLinkActivated: (link) => detail.open(link) }
                }
                titleActions: Component {
                    Row {
                        spacing: 2
                        IconButton {
                            iconPath: detail.theatre ? "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" : "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"
                            label: detail.theatre ? "Leave theatre mode (t)" : "Theatre mode (t)"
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

    Shortcut { sequence: "t"; enabled: detail.showingLive; onActivated: detail.toggleTheatre() }
    // Escape leaves theatre mode first, then goes back.
    Shortcut { sequence: "Escape"; enabled: detail.visible && !(Window.window && Window.window.videoFullscreen); onActivated: { if (detail.theatre) detail.toggleTheatre(); else detail.back() } }
}
