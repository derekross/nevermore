import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// One kind-1 note in a column.
Item {
    id: card
    property string author: ""
    property string content: ""
    property string age: ""
    property string action: ""
    /// A custom-emoji reaction's image (the action then ends in ":code:").
    property string reactionImage: ""
    readonly property bool showReactionImage: reactionImage.length > 0 && (autoload || MediaPrefs.strangerMedia)
    property string eventId: ""
    property string pubkey: ""
    property string html: ""
    property var images: []
    property bool autoload: false
    property string quotes: "[]"
    /// Articles linked in the text (JSON), shown as cards.
    property string articles: "[]"
    /// The note a like, zap or reply is about (JSON, "" for none).
    property string context: ""
    property int kind: 1
    /// Typed card for kinds beyond notes (JSON, "" for notes).
    property string kindCard: ""
    /// Hidden in threads, where the conversation is already on screen.
    property bool showContext: true
    property string replyTo: ""
    property string avatar: ""
    property string repostedBy: ""
    property var videos: []
    /// Each video's width / height where the note states it ("0.5625,0").
    property string videoShapes: ""
    /// The first web link, shown as a preview card.
    property string link: ""
    // Lightning invoices from the text, shown as cards.
    property var invoices: []
    property string shape: ""
    /// Proof of work (bits); a badge shows at or above Settings › Posting.
    property int pow: 0
    property bool onScreen: true
    // Why the note is collapsed ("" = not collapsed), and whether you opened it.
    property string hidden: ""
    property bool revealed: false
    readonly property bool collapsed: hidden.length > 0 && !revealed
    signal replyRequested()
    function repostNow() {
        if (myRepost) return
        Actions.repost(eventId)
        didRepost = true
        refresh.restart()
    }
    signal linkActivated(string link)
    property bool current: false
    /// Threads: the opened note, and the line joining it to its ancestors.
    property bool focused: false
    property bool threadAbove: false
    property bool threadBelow: false

    /// Notifications: several likes, reposts and zaps of one note (JSON, ""
    /// for a note of its own), its key in the list, and whether it's opened up.
    property string group: ""
    property string rowKey: ""
    property bool opened: false
    readonly property bool isGroup: group.length > 0
    signal openToggled()
    /// Everything from here down you had already seen: a line over it.
    property bool earlier: false
    readonly property int lineHeight: earlier ? 26 : 0

    readonly property int headerHeight: (repostedBy.length > 0 ? 22 : 0) + lineHeight
    // Reply, boost, like, zap: on anything posted (notes, highlights,
    // pictures, polls…), not on activity rows (likes, bare reposts, zaps).
    readonly property bool hasActions: eventId.length > 0 && (action === "" || [6, 7, 16, 9735].indexOf(kind) < 0)
    implicitHeight: collapsed ? collapsedRow.implicitHeight + 20 + lineHeight
                              : isGroup ? (groupLoader.item ? groupLoader.item.implicitHeight : 0) + lineHeight + (Skin.chrome === "floatingRail" ? 28 : 32)
                              : Math.max(body.implicitHeight, 44) + headerHeight + (Skin.chrome === "floatingRail" ? 28 : 32)

    /// The column's model (a Timeline): asked for this note's counts.
    property var feed: null
    /// Counts from the model (JSON, "" until known).
    property string stats: ""
    readonly property var st: stats.length > 0 ? JSON.parse(stats)
        : ({ replies: 0, reposts: 0, reactions: 0, zaps: 0, top: [], mine: "", mineId: "", reposted: false })
    // What you just did, shown at once and kept until the counts say the
    // same (a signer on another device can take longer than the next count).
    // All of it is read from `st`, never copied out of it: a copy taken as
    // the counts arrive can be of the old ones.
    property bool didRepost: false
    readonly property bool myRepost: st.reposted || didRepost
    readonly property int repostDelta: didRepost && !st.reposted ? 1 : 0
    /// Your reaction as you just left it: null = as the counts say, "" = taken back.
    property var didReact: null
    readonly property string myReaction: didReact === null ? st.mine : didReact
    readonly property int reactionDelta: didReact === null ? 0 : (didReact.length > 0 ? 1 : 0) - (st.mine.length > 0 ? 1 : 0)
    onStChanged: if (didReact !== null && (didReact.length > 0) === (st.mine.length > 0)) didReact = null
    function askStats(fresh) { if (feed && hasActions && feed.wantStats) feed.wantStats(eventId, fresh) }
    // The list recycles cards: one handed another note must forget what you
    // did to the last one (opened a hidden note, a like not yet counted).
    onEventIdChanged: {
        revealed = false
        didRepost = false; didReact = null
        askStats(false)
    }
    Component.onCompleted: askStats(false)
    Timer { id: refresh; interval: 2500; onTriggered: card.askStats(true) }

    function react(emoji) {
        if (myReaction.length > 0) return
        if (emoji.length > 0) Actions.react(eventId, emoji); else Actions.like(eventId)
        const first = JSON.parse(Actions.reactionsJson || "[]")[0] || "❤️"
        didReact = emoji.length > 0 ? emoji : first
        refresh.restart()
    }
    function toggleReaction() {
        if (myReaction.length === 0) { react(""); return }
        // Taking it back needs its event; until the counts know it, wait.
        if (st.mineId.length === 0) return
        Actions.unreact(st.mineId)
        didReact = ""
        refresh.restart()
    }
    TapHandler {
        enabled: !card.collapsed
        // Opens the thread; taps on links and buttons are handled by them first.
        // Articles open in the reader; everything else in its thread.
        onTapped: {
            if (card.isGroup) { card.openToggled(); return }
            if (card.eventId.length === 0) return
            // Streams and rooms open their own view.
            const info = card.kindCard.length > 0 ? JSON.parse(card.kindCard) : null
            if (info && (info.type === "live" || info.type === "room" || info.type === "vouch") && info.links && info.links.length > 0) card.linkActivated(info.links[0].url)
            else card.linkActivated((card.kind === 30023 ? "article:" : "thread:") + card.eventId)
        }
    }

    Row {
        visible: card.earlier
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 16; rightMargin: 16; topMargin: 6 }
        spacing: 8
        Text { id: earlierText; textFormat: Text.PlainText; text: "Earlier"; color: Skin.accent; font.family: Skin.bodyFont; font.pixelSize: 12 }
        Rectangle { width: parent.width - earlierText.width - 8; height: 1; color: Skin.accent; opacity: 0.6; anchors.verticalCenter: earlierText.verticalCenter }
    }
    Rectangle {
        anchors.fill: parent
        anchors.margins: Skin.chrome === "floatingRail" ? 6 : 0
        anchors.topMargin: card.lineHeight + (Skin.chrome === "floatingRail" ? 6 : 0)
        radius: Skin.chrome === "floatingRail" ? 16 : 0
        color: card.current ? Skin.surfaceRaised
             : Skin.chrome === "floatingRail" ? Qt.rgba(1, 1, 1, 0.05) : "transparent"
    }
    Rectangle {
        visible: Skin.chrome !== "floatingRail"
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 16; rightMargin: 16 }
        height: 1
        color: Skin.line
        opacity: 0.7
    }

    // Collapsed: a quiet line with the reason. Never deleted, one click away.
    RowLayout {
        id: collapsedRow
        visible: card.collapsed
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; verticalCenterOffset: card.lineHeight / 2; leftMargin: 16; rightMargin: 12 }
        spacing: 8
        Text {
            Layout.fillWidth: true
            text: "Hidden: " + card.hidden
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
            font.italic: true
        }
        Button {
            id: showButton
            text: "Show"
            onClicked: card.revealed = true
            contentItem: Text { textFormat: Text.PlainText; text: showButton.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
            background: Rectangle { color: "transparent"; border.width: showButton.visualFocus ? 2 : 0; border.color: Skin.link }
        }
        Button {
            id: notSpamButton
            text: "Not spam"
            onClicked: Actions.notSpam(card.pubkey)
            contentItem: Text { textFormat: Text.PlainText; text: notSpamButton.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
            background: Rectangle { color: "transparent"; border.width: notSpamButton.visualFocus ? 2 : 0; border.color: Skin.link }
        }
    }

    // "↻ Name reposted" above the original note.
    Text {
        visible: card.repostedBy.length > 0 && !card.collapsed
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 66; rightMargin: 16; topMargin: 10 + card.lineHeight }
        text: "↻  " + card.repostedBy + " reposted"
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: Skin.bodySize - 2
    }

    // Thread line between avatars of the conversation leading here.
    Rectangle {
        visible: card.threadAbove && !card.collapsed
        x: 16 + 20 - 1; width: 2; y: 0; height: 16 + card.headerHeight
        color: Skin.lineActive
    }
    Rectangle {
        visible: card.threadBelow && !card.collapsed
        x: 16 + 20 - 1; width: 2; y: 16 + card.headerHeight + 40; height: card.height - y
        color: Skin.lineActive
    }
    // The opened note: an accent bar.
    Rectangle {
        visible: card.focused && !card.collapsed
        x: Skin.chrome === "floatingRail" ? 6 : 0; width: 3
        y: Skin.chrome === "floatingRail" ? 12 : 6; height: card.height - 2 * y
        radius: 1.5
        color: Skin.accent
    }
    // Made afresh for each author: list rows are reused for other notes,
    // and a reused masked avatar could keep drawing the previous one.
    Repeater {
        model: [card.pubkey]
        Avatar {
            visible: !card.collapsed && !card.isGroup
            x: 16
            y: 16 + card.headerHeight
            size: 40
            url: card.avatar
            shape: card.shape
            name: card.author
            allowed: card.autoload || MediaPrefs.strangerMedia
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: if (card.pubkey.length > 0) card.linkActivated("profile:" + card.pubkey) }
        }
    }

    Loader {
        id: groupLoader
        active: card.isGroup
        visible: !card.collapsed
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16; topMargin: card.lineHeight + 16 }
        sourceComponent: Component {
            NoticeCard {
                group: card.group
                rowKey: card.rowKey
                feed: card.feed
                age: card.age
                context: card.context
                open: card.opened
                onLinkActivated: (link) => card.linkActivated(link)
                onToggled: card.openToggled()
            }
        }
    }

    ColumnLayout {
        id: body
        visible: !card.collapsed && !card.isGroup
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16; leftMargin: 66; topMargin: 16 + card.headerHeight }
        spacing: 6

        // Shown after being collapsed: the reason stays, with a way back
        // and the same "Not spam" choice the collapsed line had.
        RowLayout {
            visible: card.revealed && card.hidden.length > 0
            Layout.fillWidth: true
            spacing: 8
            Text {
                Layout.fillWidth: true
                text: "Hidden for: " + card.hidden
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 3
                font.italic: true
            }
            Button {
                id: rehideButton
                text: "Hide"
                onClicked: card.revealed = false
                contentItem: Text { textFormat: Text.PlainText; text: rehideButton.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 12 }
                background: Rectangle { color: "transparent"; border.width: rehideButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
            Button {
                id: revealedNotSpam
                text: "Not spam"
                onClicked: Actions.notSpam(card.pubkey)
                contentItem: Text { textFormat: Text.PlainText; text: revealedNotSpam.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                background: Rectangle { color: "transparent"; border.width: revealedNotSpam.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 4
            Text {
                id: headerLine
                Layout.fillWidth: !card.showReactionImage
                Layout.maximumWidth: card.showReactionImage ? parent.width - 26 - headerRest.implicitWidth : -1
                textFormat: Text.PlainText
                // A custom emoji reaction: "Name reacted" + its picture.
                text: card.author + (card.action.length > 0
                        ? " " + (card.showReactionImage ? card.action.replace(/\s*:[^:\s]+:$/, "") : card.action) : "")
                      + (card.showReactionImage ? "" : headerRest.text)
                // Author opens their profile.
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: if (card.pubkey.length > 0) card.linkActivated("profile:" + card.pubkey) }
                HoverHandler { cursorShape: card.pubkey.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
                elide: Text.ElideRight
            }
            Image {
                visible: card.showReactionImage
                source: card.showReactionImage ? card.reactionImage : ""
                Layout.preferredWidth: 20
                Layout.preferredHeight: 20
                sourceSize.width: 40
                sourceSize.height: 40
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                cache: true
            }
            Text {
                id: headerRest
                visible: card.showReactionImage
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: (card.replyTo.length > 0 ? "  ↳ replying to " + card.replyTo : "") + "  ·  " + card.age
                      + (card.pow > 0 && card.pow >= Math.max(1, Actions.powBadgeMin) ? "  ·  ⛏ " + card.pow : "")
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
                elide: Text.ElideRight
            }
        }
        // What this like, zap or reply is about, above it (conversation order).
        ContextNote {
            visible: card.showContext && card.context.length > 0 && !card.collapsed
            Layout.fillWidth: true
            Layout.topMargin: 2
            note: card.context.length > 0 ? JSON.parse(card.context) : ({})
            onOpen: (spec) => card.linkActivated(spec)
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            // Built in Rust from escaped content: only <br> and links we made.
            // Always the parsed form: an image-only note has no text left, and
            // falling back to the raw content would show the image's URL.
            // RichText so links can drop the underline; their color comes from
            // the skin (Rust writes a placeholder color).
            textFormat: Text.RichText
            text: card.html.split("#010203").join(Skin.link.toString())
            linkColor: Skin.link
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize
            wrapMode: Text.Wrap
            lineHeight: 1.15
            onLinkActivated: (link) => card.linkActivated(link)
            HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
        }
        KindCard {
            visible: card.kindCard.length > 0
            Layout.fillWidth: true
            Layout.topMargin: 2
            info: card.kindCard.length > 0 ? JSON.parse(card.kindCard) : ({})
            eventId: card.eventId
            author: card.pubkey
            autoload: card.autoload
            onScreen: card.onScreen
            onOpen: (link) => card.linkActivated(link)
        }
        Repeater {
            model: JSON.parse(card.quotes)
            QuoteCard {
                required property var modelData
                Layout.fillWidth: true
                Layout.topMargin: 4
                note: modelData
                onOpen: (spec) => card.linkActivated(spec)
            }
        }
        Repeater {
            model: card.collapsed ? [] : JSON.parse(card.articles)
            ArticleCard {
                required property var modelData
                Layout.fillWidth: true
                Layout.topMargin: 4
                at: modelData.at
                title: modelData.title
                summary: modelData.summary
                image: modelData.image
                author: modelData.author
                allowed: modelData.load || MediaPrefs.strangerMedia
                onScreen: card.onScreen
                onOpen: (spec) => card.linkActivated(spec)
            }
        }
        Repeater {
            model: card.collapsed ? [] : card.invoices
            InvoiceCard {
                required property string modelData
                Layout.fillWidth: true
                Layout.topMargin: 6
                invoice: modelData
                from: card.author
            }
        }
        LinkCard {
            id: linkCard
            visible: card.link.length > 0 && !card.collapsed && available
            Layout.fillWidth: true
            Layout.topMargin: 6
            url: card.link
            onOpenHere: (link) => card.linkActivated(link)
            trusted: card.autoload
            onScreen: card.onScreen
        }
        MediaStrip {
            Layout.fillWidth: true
            Layout.topMargin: 4
            images: card.images
            videos: card.videos
            videoShapes: card.videoShapes
            autoload: card.autoload
            author: card.pubkey
            noteId: card.eventId
            onScreen: card.onScreen
        }

        // Replies, reposts, reactions, zaps. Keys: r, b, f, z.
        RowLayout {
            visible: card.hasActions
            Layout.fillWidth: true
            Layout.leftMargin: -8
            Layout.topMargin: 2
            spacing: 2
            StatButton {
                iconPath: "M9 14 L4 9 l5 -5 M4 9 h11 a5 5 0 0 1 5 5 v6"
                label: "Reply (r)"
                count: card.st.replies
                onClicked: card.replyRequested()
            }
            StatButton {
                iconPath: "M17 2 l4 4 -4 4 M3 12 V10 a4 4 0 0 1 4 -4 h14 M7 22 l-4 -4 4 -4 M21 12 v2 a4 4 0 0 1 -4 4 H3"
                id: repostButton
                label: card.myRepost ? "You reposted this · quote it" : "Repost or quote (b)"
                count: card.st.reposts + card.repostDelta
                active: card.myRepost
                activeColor: Skin.link
                onClicked: { repostMenu.active = true; repostMenu.item.popup() }
                // Menus and the picker are made when first opened: a column
                // holds hundreds of cards, and nearly none are ever opened.
                Loader {
                    id: repostMenu
                    active: false
                    sourceComponent: PopMenu {
                        PopItem {
                            text: card.myRepost ? "Reposted" : "Repost"
                            enabled: !card.myRepost
                            onTriggered: card.repostNow()
                        }
                        PopItem {
                            text: "Quote…"
                            onTriggered: card.Window.window.openQuote(card.eventId, card.pubkey, card.author, card.content)
                        }
                    }
                }
            }
            StatButton {
                id: reactButton
                iconPath: "M12 21 l-8 -8 a5 5 0 0 1 7 -7 l1 1 1 -1 a5 5 0 0 1 7 7 z"
                // Yours, else the most used ones.
                images: {
                    const out = {}
                    const imgs = card.st.images || {}
                    for (const f in imgs) if (imgs[f].trusted || MediaPrefs.strangerMedia) out[f] = imgs[f].url
                    return out
                }
                emoji: card.myReaction.length > 0 ? card.myReaction
                     : card.st.top.slice(0, 2).map(t => t[0]).join("")
                label: card.myReaction.length > 0 ? "Take back your reaction"
                     : "React (f) · hold or right-click for more"
                count: Math.max(0, card.st.reactions + card.reactionDelta)
                active: card.myReaction.length > 0
                onClicked: card.toggleReaction()
                function pick() { if (card.myReaction.length === 0) { picker.active = true; picker.item.open() } }
                onPressAndHold: pick()
                TapHandler { acceptedButtons: Qt.RightButton; onTapped: reactButton.pick() }
                Loader {
                    id: picker
                    active: false
                    sourceComponent: Popup {
                        id: faces
                        y: -height - 4
                        padding: 4
                        background: Rectangle {
                            color: Skin.chrome === "floatingRail" ? "#1a1228" : Skin.surfaceRaised
                            radius: Skin.avatarRound ? height / 2 : Skin.radius / 2
                            border.width: 1
                            border.color: Skin.lineActive
                        }
                        contentItem: Row {
                            spacing: 2
                            Repeater {
                                model: JSON.parse(Actions.reactionsJson || "[]")
                                AbstractButton {
                                    id: face
                                    required property string modelData
                                    implicitWidth: 36; implicitHeight: 36
                                    hoverEnabled: true
                                    Accessible.name: "React " + modelData
                                    onClicked: { faces.close(); card.react(modelData) }
                                    background: Rectangle { radius: width / 2; color: face.hovered || face.visualFocus ? Skin.surface : "transparent" }
                                    contentItem: Text { textFormat: Text.PlainText; text: face.modelData; font.pixelSize: face.hovered ? 22 : 19
                                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                }
                            }
                        }
                    }
                }
            }
            StatButton {
                iconPath: "M13 2L4 14h7l-1 8 9-12h-7z"
                label: "Zap (z)"
                count: card.st.zaps
                activeColor: Skin.accent
                onClicked: card.Window.window.openZap(card.pubkey, card.eventId, card.author)
            }
            Item { Layout.fillWidth: true }
            IconButton {
                implicitWidth: 30
                implicitHeight: 30
                iconPath: "M5 12h.01M12 12h.01M19 12h.01"
                label: "More"
                function menu() { Actions.loadBookmarks(); noteMenu.active = true; noteMenu.item.popup() }
                id: moreButton
                onClicked: menu()
                // Test hook (--ephemeral only), on your own note: --tap=delete-menu
                // opens this menu, delete-ask asks to delete it, delete-now deletes it.
                // --tap=repost reposts it.
                Timer {
                    readonly property string tap: card.Window.window && card.Window.window.arg ? card.Window.window.arg("tap") : ""
                    running: card.pubkey === Session.hex && (tap.startsWith("delete-") || (tap === "repost" && card.repostedBy.length === 0))
                    interval: 3000
                    onTriggered: {
                        if (tap === "repost") { card.repostNow(); return }
                        if (tap === "delete-menu") moreButton.menu()
                        else if (tap === "delete-ask") card.Window.window.confirmDelete(card.eventId, "note")
                        else if (tap === "delete-now") Actions.deleteEvent(card.eventId)
                    }
                }
                Loader {
                    id: noteMenu
                    active: false
                    sourceComponent: PopMenu {
                        // Your own: delete it (NIP-09). Otherwise: mute and report.
                        PopItem { danger: true; visible: card.pubkey === Session.hex; height: visible ? implicitHeight : 0
                            text: "Delete…"
                            onTriggered: card.Window.window.confirmDelete(card.eventId, card.kind === 30023 ? "article" : "note") }
                        PopItem { danger: true; visible: card.pubkey !== Session.hex; height: visible ? implicitHeight : 0
                            text: "Mute " + card.author; onTriggered: Actions.mute("person", card.pubkey, true) }
                        PopItem { danger: true; text: "Mute this thread"; onTriggered: Actions.mute("thread", card.eventId, true) }
                        PopItem { danger: true; visible: card.pubkey !== Session.hex; height: visible ? implicitHeight : 0
                            text: "Report…"; onTriggered: card.Window.window.openReport(card.pubkey, card.eventId, card.author) }
                        PopSeparator {}
                        // One or the other, by whether it's bookmarked now.
                        PopItem { readonly property bool saved: card.eventId.length > 0 && Actions.bookmarks.indexOf(card.eventId) >= 0
                            text: saved ? "Remove bookmark" : "Bookmark (private)"
                            onTriggered: Actions.bookmark(card.eventId, !saved) }
                        PopItem { visible: card.action === "shared a column"; height: visible ? implicitHeight : 0
                            text: "Add this column…"; onTriggered: card.Window.window.importColumn(Nav.quoteLink(card.eventId, card.pubkey)) }
                        // Streams and rooms: share them by their address.
                        PopItem { readonly property var info: card.kindCard.length > 0 ? JSON.parse(card.kindCard) : ({})
                            visible: (info.naddr || "").length > 0; height: visible ? implicitHeight : 0
                            text: info.type === "room" ? "Copy link to this room" : "Copy link to this stream"
                            onTriggered: card.Window.window.copyText("nostr:" + info.naddr) }
                        PopItem { readonly property var info: card.kindCard.length > 0 ? JSON.parse(card.kindCard) : ({})
                            visible: (info.naddr || "").length > 0; height: visible ? implicitHeight : 0
                            text: "Share as a note…"
                            onTriggered: card.Window.window.quoteAddress(info.naddr, info.title || (info.type === "room" ? "Audio room" : "Live stream"), card.author) }
                        PopItem { text: "Copy event"; onTriggered: card.Window.window.copyText(Nav.quoteLink(card.eventId, card.pubkey)) }
                        PopItem { text: "Show JSON"; onTriggered: card.Window.window.showJson(card.eventId) }
                        PopItem { text: "Broadcast to my relays"; onTriggered: Actions.broadcastEvent(card.eventId) }
                        PopItem { text: "Open " + card.author; onTriggered: card.linkActivated("profile:" + card.pubkey) }
                    }
                }
            }
        }
    }
}
