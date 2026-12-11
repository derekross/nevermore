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
    property string eventId: ""
    property string pubkey: ""
    property string html: ""
    property var images: []
    property bool autoload: false
    property string quotes: "[]"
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
    /// The first web link, shown as a preview card.
    property string link: ""
    property string shape: ""
    /// Proof of work (bits); a badge shows at or above Settings › Posting.
    property int pow: 0
    property bool onScreen: true
    // Why the note is collapsed ("" = not collapsed), and whether you opened it.
    property string hidden: ""
    property bool revealed: false
    readonly property bool collapsed: hidden.length > 0 && !revealed
    signal replyRequested()
    signal linkActivated(string link)
    property bool current: false
    /// Threads: the opened note, and the line joining it to its ancestors.
    property bool focused: false
    property bool threadAbove: false
    property bool threadBelow: false

    readonly property int headerHeight: repostedBy.length > 0 ? 22 : 0
    readonly property bool hasActions: eventId.length > 0 && action === ""
    // A long header ("↳ replying to …") has no room for the buttons beside
    // it: they go under the note instead, in space kept for them.
    readonly property bool actionsBelow: hasActions && headerLine.implicitWidth > body.width - actionBar.width - 8
    implicitHeight: collapsed ? collapsedRow.implicitHeight + 20
                              : Math.max(body.implicitHeight, 44) + headerHeight + (Skin.chrome === "floatingRail" ? 28 : 32)
                                + (actionsBelow ? actionBar.height + 2 : 0)
    readonly property bool showActions: card.current || hover.hovered || card.activeFocus
    HoverHandler { id: hover }
    TapHandler {
        enabled: !card.collapsed
        // Opens the thread; taps on links and buttons are handled by them first.
        // Articles open in the reader; everything else in its thread.
        onTapped: {
            if (card.eventId.length === 0) return
            // Streams and rooms open their own view.
            const info = card.kindCard.length > 0 ? JSON.parse(card.kindCard) : null
            if (info && (info.type === "live" || info.type === "room" || info.type === "vouch") && info.links && info.links.length > 0) card.linkActivated(info.links[0].url)
            else card.linkActivated((card.kind === 30023 ? "article:" : "thread:") + card.eventId)
        }
    }

    Rectangle {
        anchors.fill: parent
        anchors.margins: Skin.chrome === "floatingRail" ? 6 : 0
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
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 12 }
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
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 66; rightMargin: 16; topMargin: 10 }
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
    Avatar {
        visible: !card.collapsed
        x: 16
        y: 16 + card.headerHeight
        size: 40
        url: card.avatar
        shape: card.shape
        name: card.author
        allowed: card.autoload || MediaPrefs.strangerMedia
        TapHandler { onTapped: if (card.pubkey.length > 0) card.linkActivated("profile:" + card.pubkey) }
    }

    ColumnLayout {
        id: body
        visible: !card.collapsed
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16; leftMargin: 66; topMargin: 16 + card.headerHeight }
        spacing: 6

        Text {
            id: headerLine
            Layout.fillWidth: true
            textFormat: Text.PlainText
            text: card.author + (card.action.length > 0 ? " " + card.action : "")
                  + (card.replyTo.length > 0 ? "  ↳ replying to " + card.replyTo : "") + "  ·  " + card.age
                  + (card.pow > 0 && card.pow >= Math.max(1, Actions.powBadgeMin) ? "  ·  ⛏ " + card.pow : "")
            // Author opens their profile.
            TapHandler { onTapped: if (card.pubkey.length > 0) card.linkActivated("profile:" + card.pubkey) }
            HoverHandler { cursorShape: card.pubkey.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
            elide: Text.ElideRight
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
        LinkCard {
            id: linkCard
            visible: card.link.length > 0 && !card.collapsed && available
            Layout.fillWidth: true
            Layout.topMargin: 6
            url: card.link
            trusted: card.autoload
            onScreen: card.onScreen
        }
        MediaStrip {
            Layout.fillWidth: true
            Layout.topMargin: 4
            images: card.images
            videos: card.videos
            autoload: card.autoload
            author: card.pubkey
            onScreen: card.onScreen
        }

    }

        // Reply, repost, like. Shown on hover or for the selected note
        // (always there for keyboard and screen-reader users via r / b / f).
    Row {
        id: actionBar
        x: card.width - width - 10
        y: card.actionsBelow ? card.height - height - (Skin.chrome === "floatingRail" ? 10 : 6) : 6 + card.headerHeight
        visible: card.hasActions && card.showActions && !card.collapsed
        spacing: 0
        z: 2
            Repeater {
                model: [
                    { label: "Reply", key: "r", path: "M9 14L4 9l5-5M4 9h11a5 5 0 015 5v6" },
                    { label: "Repost", key: "b", path: "M17 2l4 4-4 4M3 12V10a4 4 0 014-4h14M7 22l-4-4 4-4M21 12v2a4 4 0 01-4 4H3" },
                    { label: "Like", key: "f", path: "M12 21l-8-8a5 5 0 017-7l1 1 1-1a5 5 0 017 7z" },
                    { label: "Zap", key: "z", path: "M13 2L4 14h7l-1 8 9-12h-7z" }
                ]
                IconButton {
                    required property var modelData
                    implicitWidth: 32
                    implicitHeight: 32
                    iconPath: modelData.path
                    label: modelData.label + " (" + modelData.key + ")"
                    onClicked: {
                        if (modelData.label === "Reply") card.replyRequested()
                        else if (modelData.label === "Repost") Actions.repost(card.eventId)
                        else if (modelData.label === "Zap") card.Window.window.openZap(card.pubkey, card.eventId, card.author)
                        else Actions.like(card.eventId)
                    }
                }
            }
        IconButton {
            implicitWidth: 32
            implicitHeight: 32
            iconPath: "M5 12h.01M12 12h.01M19 12h.01"
            label: "More"
            onClicked: noteMenu.popup()
            PopMenu {
                id: noteMenu
                PopItem { danger: true; text: "Mute " + card.author; onTriggered: Actions.mute("person", card.pubkey, true) }
                PopItem { danger: true; text: "Mute this thread"; onTriggered: Actions.mute("thread", card.eventId, true) }
                PopItem { danger: true; text: "Report…"; onTriggered: card.Window.window.openReport(card.pubkey, card.eventId, card.author) }
                PopSeparator {}
                PopItem { text: "Bookmark (private)"; onTriggered: Actions.bookmark(card.eventId, true) }
                PopItem { text: "Remove bookmark"; onTriggered: Actions.bookmark(card.eventId, false) }
                PopItem { visible: card.action === "shared a column"; height: visible ? implicitHeight : 0
                    text: "Add this column…"; onTriggered: card.Window.window.importColumn(Nav.link("note", card.eventId)) }
                PopItem { text: "Copy link"; onTriggered: card.Window.window.copyText(Nav.link("note", card.eventId)) }
                PopItem { text: "Open " + card.author; onTriggered: card.linkActivated("profile:" + card.pubkey) }
            }
        }
    }
}
