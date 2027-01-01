import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A deck column: a titled, independently scrolling feed.
FocusScope {
    id: column
    property string title: ""
    property string subtitle: ""
    property bool active: false
    /// Whether the column is within the deck's visible width (the deck
    /// keeps columns scrolled out of sight alive).
    property bool inView: true
    /// Whether anything in this column can be seen at all: not when the
    /// column is hidden (focus mode, theatre mode), scrolled out of the
    /// deck's view, or the window is minimised. GIFs and videos play only
    /// while it is.
    readonly property bool showing: visible && inView
        && !!Window.window && Window.window.visibility !== Window.Minimized && Window.window.visibility !== Window.Hidden
    // A banner that can shrink (profiles) does once you scroll into the
    // list, and opens again back at the top.
    property bool bannerCompact: false
    /// The same for a `body` that scrolls under the banner and says when.
    property bool bodyScrolled: false
    property alias model: list.model
    property alias listView: list
    property alias currentIndex: list.currentIndex
    /// Threads: the note that was opened. It's highlighted, the conversation
    /// before it is joined by a thread line, and it's scrolled into view.
    property string focusId: ""
    property int focusIndex: -1
    /// Smoothly back to the newest post (a long way: jump close, then glide).
    function scrollToTop() {
        if (list.contentY - list.originY > list.height * 3) list.contentY = list.originY + list.height
        toTop.from = list.contentY
        toTop.to = list.originY
        toTop.restart()
        list.currentIndex = 0
    }
    function findFocus() {
        if (focusId.length === 0 || !list.model) return
        const i = list.model.indexOf(focusId)
        if (i !== focusIndex) {
            focusIndex = i
            if (i >= 0) { list.currentIndex = i; list.positionViewAtIndex(i, ListView.Contain) }
        }
    }
    Connections { target: list; function onCountChanged() { column.findFocus() } }
    // Optional content between the title and the list (e.g. a profile header).
    property Component banner: null
    // Optional buttons in the title bar (e.g. back / close).
    property Component titleActions: null
    // Optional content shown instead of the feed (e.g. a profile's About tab).
    property Component body: null
    /// What `body` made, once it's loaded (null until then).
    readonly property alias bodyItem: bodyLoader.item

    /// The Notifications column: a bar that picks the sort, cards you can
    /// open up (by key, as cards move), and a line under what's new.
    property bool notices: false
    property var openCards: ({})
    /// You've looked at what's here.
    signal looked()

    signal replyRequested(var note)
    signal linkActivated(string link)
    /// It shows people TrustR trusts, and TrustR is off.
    property bool needsTrustr: false
    signal openTrust()
    // The selected note, for keyboard actions: { id, author, content } or null.
    function currentNote() {
        const item = list.currentItem
        return item && !item.isGroup && item.eventId.length > 0 ? { id: item.eventId, author: item.author, content: item.content, pubkey: item.pubkey } : null
    }
    /// React to (or take back the reaction on) the selected note; true if it could.
    function reactToCurrent() {
        const item = list.currentItem
        if (!item || !item.hasActions || !item.toggleReaction) return false
        item.toggleReaction()
        return true
    }
    function next() { list.incrementCurrentIndex() }
    function previous() { list.decrementCurrentIndex() }

    implicitWidth: 380

    Rectangle {
        id: frame
        anchors.fill: parent
        color: Skin.chrome === "rail" ? "transparent" : Skin.surface
        radius: Skin.chrome === "floatingRail" ? Skin.radius : 0
        border.width: Skin.chrome === "rail" ? 0 : Skin.borderWidth
        border.color: column.active ? Skin.lineActive : Skin.line
        clip: true

        // Gothic: hairline divider instead of a frame.
        Rectangle {
            visible: Skin.chrome === "rail"
            anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
            width: 1
            color: Skin.line
        }

        Column {
            id: header
            anchors { left: parent.left; right: parent.right; top: parent.top }
            topPadding: Skin.chrome === "workspaceBar" ? 10 : 20
            bottomPadding: Skin.chrome === "workspaceBar" ? 10 : 12
            leftPadding: 20
            rightPadding: 20
            spacing: 2
            Text {
                textFormat: Text.PlainText
                width: parent.width - 40 - (titleActionsLoader.item ? titleActionsLoader.item.width : 0)
                text: Skin.chrome === "workspaceBar" ? column.title.toLowerCase() : column.title
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.titleSize
                font.weight: Skin.titleWeight
                elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            Text {
                textFormat: Text.PlainText
                width: parent.width - 40
                visible: text.length > 0
                text: column.body === null && column.model && column.model.status && column.model.status.length > 0 ? column.model.status : column.subtitle
                color: Skin.textMuted
                font.family: Skin.chrome === "workspaceBar" ? Skin.monoFont : Skin.bodyFont
                font.pixelSize: Skin.chrome === "workspaceBar" ? 11 : 13
                font.italic: Skin.chrome === "rail"
                elide: Text.ElideRight
            }
        }
        Loader {
            id: titleActionsLoader
            anchors { right: parent.right; top: parent.top; rightMargin: 8; topMargin: 8 }
            sourceComponent: column.titleActions
        }
        Loader {
            id: bannerLoader
            anchors { left: parent.left; right: parent.right; top: header.bottom }
            sourceComponent: column.banner
            height: item ? item.implicitHeight : 0
            Behavior on height { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
        }
        // Test hook (--scroll=N): scroll columns down N pixels.
        Timer {
            interval: 7000
            running: column.Window.window && column.Window.window.arg && column.Window.window.arg("scroll").length > 0
            onTriggered: list.contentY = list.originY + parseInt(column.Window.window.arg("scroll"))
        }
        // Test hook (--opencards=1): every notification card opened up.
        readonly property bool allOpen: column.notices && !!column.Window.window && !!column.Window.window.arg && column.Window.window.arg("opencards").length > 0
        Binding {
            when: bannerLoader.item !== null && bannerLoader.item.compact !== undefined
            target: bannerLoader.item
            property: "compact"
            value: column.body === null ? column.bannerCompact : column.bodyScrolled
        }
        Rectangle {
            anchors { left: parent.left; right: parent.right; top: bannerLoader.bottom }
            height: 1
            color: Skin.line
            visible: Skin.chrome !== "floatingRail"
        }

        Loader {
            id: noticeBar
            active: column.notices
            visible: active
            anchors { left: parent.left; right: parent.right; top: bannerLoader.bottom; topMargin: 1 }
            height: active && item ? item.implicitHeight : 0
            sourceComponent: Component { NoticeBar { feed: list.model; onPicked: { list.positionViewAtBeginning(); fillUp.left = 10 } } }
        }
        // A sort with little in it doesn't fill the column, and what can't
        // scroll never asks for more: look back a few pages.
        Timer {
            id: fillUp
            property int left: 10
            interval: 800; repeat: true
            running: column.notices && column.showing && left > 0 && list.contentHeight < list.height
            onTriggered: { left--; if (list.model && list.model.loadOlder) list.model.loadOlder() }
        }
        Loader {
            id: bodyLoader
            anchors { left: parent.left; right: parent.right; top: bannerLoader.bottom; bottom: parent.bottom; topMargin: 1 }
            sourceComponent: column.body
            active: column.body !== null
        }
        ListView {
            id: list
            visible: column.body === null
            anchors { left: parent.left; right: parent.right; top: noticeBar.active ? noticeBar.bottom : bannerLoader.bottom; bottom: parent.bottom
                      topMargin: 1; leftMargin: frame.border.width; rightMargin: frame.border.width; bottomMargin: frame.border.width }
            clip: true
            reuseItems: true
            focus: true
            keyNavigationEnabled: false
            highlightMoveDuration: 120
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            onMovementEnded: if (column.notices) column.looked()
            // Two screens from the bottom: fetch the page before (it's
            // ignored while one is loading or once the feed runs out).
            onContentYChanged: {
                if (count > 0 && contentY + height > contentHeight - height * 2 && model && model.loadOlder) model.loadOlder()
                // Collapse only when there's enough below to stay scrolled
                // (else the header would flap open and shut).
                if (!bannerLoader.item) return
                if (!column.bannerCompact && contentY - originY > 120 && contentHeight > height + 400) column.bannerCompact = true
                else if (column.bannerCompact && atYBeginning) column.bannerCompact = false
            }
            delegate: NoteCard {
                required property var model
                required property int index
                author: model.author
                content: model.content
                age: model.age
                action: model.action
                eventId: model.eventId
                pubkey: model.pubkey
                hidden: model.hidden
                quotes: model.quotes
                articles: model.articles
                replyTo: model.replyTo
                avatar: model.avatar
                repostedBy: model.repostedBy
                videos: model.videos
                videoShapes: model.videoShapes
                link: model.link
                invoices: model.invoices
                context: model.context
                kind: model.kind
                kindCard: model.card
                stats: model.stats
                reactionImage: model.reactionImage
                feed: list.model
                group: model.group
                rowKey: model.rowKey
                opened: column.openCards[model.rowKey] === true || frame.allOpen
                onOpenToggled: { const o = Object.assign({}, column.openCards); o[rowKey] = !opened; column.openCards = o }
                earlier: column.notices && !!list.model && list.model.divider === model.rowKey
                showContext: column.focusId.length === 0
                focused: column.focusId.length > 0 && index === column.focusIndex
                threadAbove: column.focusIndex > 0 && index > 0 && index <= column.focusIndex
                threadBelow: column.focusIndex > 0 && index < column.focusIndex
                pow: model.pow
                shape: model.shape
                // On screen (with a little margin): videos and GIFs play only then.
                onScreen: column.showing && y + height > list.contentY - 50 && y < list.contentY + list.height + 50
                html: model.html
                images: model.images
                autoload: model.autoload
                onLinkActivated: (link) => { if (column.notices) column.looked(); column.linkActivated(link) }
                onReplyRequested: column.replyRequested({ id: eventId, author: author, content: content, pubkey: pubkey })
                width: ListView.view.width
                current: column.active && ListView.isCurrentItem
            }
        }
        // A column of people TrustR trusts, while TrustR is off (the line above says so).
        Button {
            id: trustButton
            visible: column.body === null && column.needsTrustr
            anchors { left: list.left; top: list.top; margins: 20 }
            text: "Turn on TrustR"
            onClicked: column.openTrust()
            contentItem: Text {
                textFormat: Text.PlainText; text: trustButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitHeight: 34; implicitWidth: 130; radius: Skin.pill > 0 ? 17 : 0; color: trustButton.hovered ? Skin.surfaceRaised : "transparent"
                border.width: trustButton.visualFocus ? 2 : 1; border.color: trustButton.visualFocus ? Skin.link : Skin.line }
        }
        // Scrolled a screen or more down: back to the top in one click.
        AbstractButton {
            id: topButton
            readonly property bool wanted: list.visible && list.contentY - list.originY > list.height
            anchors { right: list.right; bottom: list.bottom; rightMargin: 14; bottomMargin: 14 }
            width: 40; height: 40
            z: 5
            opacity: wanted ? 1 : 0
            visible: opacity > 0
            enabled: wanted
            Behavior on opacity { NumberAnimation { duration: 150 } }
            hoverEnabled: true
            focusPolicy: Qt.TabFocus
            Accessible.name: "Back to the top"
            ToolTip.visible: hovered
            ToolTip.text: "Back to the top"
            ToolTip.delay: 500
            onClicked: column.scrollToTop()
            background: Rectangle {
                radius: width / 2
                color: topButton.hovered ? Skin.accent : Skin.surfaceRaised
                border.width: topButton.visualFocus ? 2 : 1
                border.color: topButton.visualFocus ? Skin.link : Skin.lineActive
            }
            contentItem: Text {
                textFormat: Text.PlainText
                text: "↑"
                color: topButton.hovered ? Skin.onAccent : Skin.text
                font.family: Skin.bodyFont; font.pixelSize: 18; font.weight: Font.DemiBold
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            }
        }
        NumberAnimation { id: toTop; target: list; property: "contentY"; duration: 260; easing.type: Easing.OutCubic
            onFinished: { list.positionViewAtBeginning(); column.bannerCompact = false } }
    }
}
