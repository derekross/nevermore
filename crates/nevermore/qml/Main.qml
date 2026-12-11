import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import app.nevermore

Window {
    id: root
    width: 1440
    height: 900
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    title: "Nevermore"
    color: Skin.bg

    property int activeColumn: 0
    // Adding another account shows the sign-in screen over the deck.
    property bool addingAccount: false
    // Signing in to a different account ends "adding an account".
    property string lastNpub: ""
    Connections {
        target: Session
        function onChanged() {
            if (Session.state === "signedIn" && Session.npub !== root.lastNpub) root.addingAccount = false
            if (Session.state === "signedIn") root.lastNpub = Session.npub
            if (Session.state === "signedIn" && root.arg("open") === "settings") settingsPanel.open()
            if (Session.state === "signedIn" && root.arg("open") === "compose") composer.compose()
            if (Session.state === "signedIn" && /^((profile|thread|search):|bookmarks$)/.test(root.arg("open"))) detail.open(root.arg("open"))
        }
    }
    readonly property var columns: [
        { title: "Notes", subtitle: "New posts from people you follow", set: "notes" },
        { title: "Conversations", subtitle: "Replies from people you follow", set: "conversations" },
        { title: "Notifications", subtitle: "Replies, zaps and follows", set: "notifications" },
        { title: "Articles", subtitle: "Long-form from your lists", set: "articles" }
    ]

    Rectangle { anchors.fill: parent; color: Skin.bg }

    // Neon glow fields behind the glass panels.
    Item {
        anchors.fill: parent
        visible: Skin.glow
        GlowField { x: -380; y: -440; size: 1200; color: Qt.rgba(0.56, 0.27, 1, 0.42) }
        GlowField { x: parent.width - 700; y: parent.height - 640; size: 1300; color: Qt.rgba(0.27, 0.1, 0.6, 0.55) }
    }

    SignIn {
        anchors.fill: parent
        visible: Session.state !== "signedIn" || root.addingAccount
        z: 1
        onBack: root.addingAccount = false
    }

    ColumnLayout {
        anchors.fill: parent
        visible: Session.state === "signedIn"
        anchors.margins: Skin.chrome === "floatingRail" ? 16 : 0
        spacing: 0

        WorkspaceBar {
            Layout.fillWidth: true
            visible: Skin.chrome === "workspaceBar"
            decks: ["home", "build", "live", "read"]
            status: OmarchyTheme.themeName.length > 0 ? "theme: " + OmarchyTheme.themeName : ""
            onPaletteRequested: palette.open()
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: Skin.chrome === "workspaceBar" ? Skin.gap : 0
            spacing: Skin.gap

            Rail {
                Layout.fillHeight: true
                visible: Skin.chrome !== "workspaceBar"
                onNavigate: (target) => {
                    if (target === "compose") composer.compose()
                    else if (target === "assistant") palette.open()
                    else if (target === "settings") settingsPanel.open()
                    else if (target === "profile") detail.open("nostr:" + Session.npub)
                    else if (target === "search") searchBox.open()
                    else if (target === "bookmarks") detail.open("bookmarks")
                }
            }

            ListView {
                id: deck
                // Built once signed in; rebuilt (fresh timelines) when you switch accounts.
                property string account: Session.state === "signedIn" ? Session.npub : ""
                onAccountChanged: { model = []; if (account.length > 0) model = root.columns }
                Layout.fillWidth: true
                Layout.fillHeight: true
                orientation: ListView.Horizontal
                spacing: Skin.gap
                clip: true
                model: []
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: root.activeColumn
                highlightFollowsCurrentItem: true
                highlightMoveDuration: 150
                delegate: DeckColumn {
                    id: col
                    required property int index
                    required property var modelData
                    width: 380
                    height: ListView.view.height
                    title: modelData.title
                    subtitle: modelData.subtitle
                    active: index === root.activeColumn
                    model: Timeline { Component.onCompleted: open(col.modelData.set) }
                    onReplyRequested: (note) => composer.replyToNote(note)
                    onLinkActivated: (link) => root.openLink(link)
                }
            }

            DetailColumn {
                id: detail
                Layout.fillHeight: true
                Layout.preferredWidth: implicitWidth
                onReplyRequested: (note) => composer.replyToNote(note)
                onLinkActivated: (link) => root.openLink(link)
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            visible: Skin.chrome === "workspaceBar"
            color: Skin.bg
            Rectangle { anchors { left: parent.left; right: parent.right; top: parent.top } height: 1; color: Skin.line }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                x: 14
                text: "j/k move    h/l column    n new    / search    r reply    f like    z zap    b repost    ctrl+k assistant    ctrl+, settings"
                color: Skin.textMuted
                font.family: Skin.monoFont
                font.pixelSize: 11
            }
        }
    }

    // Links from note content. nostr: and hashtag: stay in the app.
    function openLink(link) {
        if (link.startsWith("nostr:") || link.startsWith("hashtag:")
            || link.startsWith("profile:") || link.startsWith("thread:") || link.startsWith("search:") || link === "bookmarks") detail.open(link)
        else if (link.startsWith("https://") || link.startsWith("http://")) Qt.openUrlExternally(link)
    }

    CommandPalette { id: palette }
    SearchBox { id: searchBox; onOpenSpec: (spec) => detail.open(spec) }
    ReportDialog { id: reportDialog }
    ZapDialog { id: zapDialog }
    // Used by note and profile menus.
    function openReport(pubkey, eventId, name) { reportDialog.openFor(pubkey, eventId, name) }
    function openZap(pubkey, eventId, name) { zapDialog.openFor(pubkey, eventId, name) }
    function copyText(text) { clip.text = text; clip.selectAll(); clip.copy(); Actions.notify("Copied") }
    TextEdit { id: clip; visible: false }
    Composer { id: composer }
    Notice { anchors.horizontalCenter: parent.horizontalCenter; anchors.bottom: parent.bottom; anchors.bottomMargin: 44; z: 5 }
    SettingsPanel { id: settingsPanel; onAddAccountRequested: root.addingAccount = true }

    // Developer flags: --skin=<name> forces a skin for this run (not saved);
    // --screenshot=<path> saves the window after the first columns load, then quits.
    function arg(name) {
        const prefix = "--" + name + "="
        const a = Qt.application.arguments.find(x => x.startsWith(prefix))
        return a ? a.substring(prefix.length) : ""
    }
    Component.onCompleted: {
        const forced = arg("skin")
        if (forced.length > 0) Skin.name = forced
        if (arg("screenshot").length > 0) {
            const delay = parseInt(arg("screenshot-delay"))
            if (delay > 0) shotTimer.interval = delay
            shotTimer.start()
        }
    }
    Timer {
        id: shotTimer
        interval: 1500
        onTriggered: root.contentItem.grabToImage(r => { r.saveToFile(root.arg("screenshot")); Qt.quit() })
    }

    // Vim-style navigation across the deck.
    function columnAt(i) { return deck.itemAtIndex(i) }
    Shortcut { sequence: "l"; enabled: root.keysLive; onActivated: root.activeColumn = Math.min(root.activeColumn + 1, root.columns.length - 1) }
    Shortcut { sequence: "h"; enabled: root.keysLive; onActivated: root.activeColumn = Math.max(root.activeColumn - 1, 0) }
    Shortcut { sequence: "j"; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c) c.next() } }
    Shortcut { sequence: "k"; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c) c.previous() } }
    // Note actions on the selected note.
    readonly property bool keysLive: Session.state === "signedIn" && !palette.visible && !composer.visible && !settingsPanel.visible && !searchBox.visible
    function selectedNote() { const c = root.columnAt(root.activeColumn); return c ? c.currentNote() : null }
    Shortcut { sequence: "n"; enabled: root.keysLive; onActivated: composer.compose() }
    Shortcut { sequence: "/"; enabled: root.keysLive; onActivated: searchBox.open() }
    Shortcut { sequence: "r"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) composer.replyToNote(n) } }
    Shortcut { sequence: "f"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) Actions.like(n.id) } }
    Shortcut { sequence: "z"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) root.openZap(n.pubkey, n.id, n.author) } }
    Shortcut { sequence: "b"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) Actions.repost(n.id) } }
    Shortcut { sequence: "Ctrl+,"; enabled: Session.state === "signedIn"; onActivated: settingsPanel.open() }
    Shortcut { sequence: "Ctrl+K"; onActivated: palette.visible ? palette.close() : palette.open() }
    Shortcut { sequence: "Ctrl+Shift+S"; onActivated: Skin.cycle() }
}
