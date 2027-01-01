import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtCore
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
    readonly property bool trustrOff: Actions.trustrJson.length > 0 && JSON.parse(Actions.trustrJson).on !== true
    // Focus mode: just the active column, centred at a reading width.
    // h / l still move between columns.
    property bool focusMode: false
    /// A video is full screen (it takes Escape and F11 while it is).
    property bool videoFullscreen: false
    readonly property int focusWidth: Math.min(680, deck.width - 2 * Skin.gap)
    // Adding another account shows the sign-in screen over the deck.
    property bool addingAccount: false
    // Signing in to a different account ends "adding an account".
    property string lastNpub: ""
    Connections {
        target: Session
        function onChanged() {
            if (Session.state === "signedIn" && Session.npub !== root.lastNpub) root.addingAccount = false
            root.openWaitingLink()
            if (Session.state === "signedIn") { root.lastNpub = Session.npub; Session.refreshSettings(); NoteDrafts.refresh() }
            if (Session.state === "signedIn" && root.arg("open") === "write" && !articleEditor.visible) { articleEditor.startNew(); articleEditor.open() }
            if (Session.state === "signedIn" && root.arg("open").startsWith("edit:") && !articleEditor.visible) articleEditor.editArticle(root.arg("open").slice(5))
            if (Session.state === "signedIn" && root.arg("open") === "settings") { if (root.arg("tab").length > 0) settingsPanel.it().tab = root.arg("tab"); settingsPanel.open(); if (root.arg("settingsend").length > 0) settingsEndTimer.start(); if (root.arg("old").length > 0) settingsPanel.startMigration(root.arg("old")) }
            if (Session.state === "signedIn" && root.arg("open") === "compose") { composer.compose(); if (root.arg("mode").length > 0) composer.testMode(root.arg("mode")) }
            // Test hooks: type into a new note (mention suggestions); with
            // --mention-post, pick the first suggestion and post it.
            if (Session.state === "signedIn" && root.arg("type").length > 0) { composer.compose(); composer.testType(root.arg("type")); if (root.arg("mention-post").length > 0) composer.testMentionPost(root.arg("mention-post")) }
            if (Session.state === "signedIn" && root.arg("voice").length > 0) { composer.compose(); composer.testVoice(parseInt(root.arg("voice"))) }
            if (Session.state === "signedIn" && root.arg("open") === "reply") replyTimer.start()
            if (Session.state === "signedIn" && root.arg("open") === "addcolumn") { columnBuilder.create(); if (root.arg("who").length > 0) columnBuilder.update(f => f.sources[0].who = root.arg("who")); if (root.arg("rule").length > 0) columnBuilder.update(f => f.rule = root.arg("rule")); if (root.arg("pick").length > 0) pickLater.start() }
            if (Session.state === "signedIn" && root.arg("open") === "constellation" && !constellation.visible) { constellation.open(); if (root.arg("pick").length > 0) constellation.it().testPick(parseInt(root.arg("pick"))); if (root.arg("sharepng").length > 0) constellation.it().testShare(root.arg("sharepng"), root.arg("sharefaces").length > 0) }
            if (Session.state === "signedIn" && root.arg("open") === "palette") commandPalette.open()
            if (root.arg("mpv").length > 0 && Qt.application.arguments.indexOf("--ephemeral") >= 0) MediaPrefs.mpvLive = root.arg("mpv") === "1"
            if (Session.state === "signedIn" && root.arg("open") === "dashboard") dashTimer.start()
            if (Session.state === "signedIn" && root.arg("open") === "deckmenu") deckMenu.popup(90, 200)
            if (Session.state === "signedIn" && root.arg("open") === "gifs") { composer.compose(); gifTimer.start() }
            if (Session.state === "signedIn" && root.arg("open") === "emoji") { composer.compose(); emojiTimer.start() }
            if (Session.state === "signedIn" && root.arg("open") === "myprofile") detail.open("nostr:" + Session.npub)
            if (Session.state === "signedIn" && root.arg("open").startsWith("profile:")) detail.open(root.arg("open"))
            // Test hook: a stream at a size (0 a column, 1 wide, 2 the whole window), and how wide.
            if (Session.state === "signedIn" && root.arg("open").startsWith("live:")) {
                if (root.arg("livesize").length > 0) detail.livePrefs.size = parseInt(root.arg("livesize"))
                if (root.arg("livewide").length > 0) detail.livePrefs.wide = parseInt(root.arg("livewide"))
                detail.open(root.arg("open"))
            }
            if (Session.state === "signedIn" && root.arg("replyto").length > 0)
                composer.replyToNote({ id: "", author: "Test", content: "A note to reply to.", pubkey: root.arg("replyto") })
            if (Session.state === "signedIn" && root.arg("open") === "quote") quoteTimer.start()
            if (Session.state === "signedIn" && root.arg("gallery").length > 0)
                testGallery.showAll(root.arg("gallery").split(",").map(u => ({ url: u, video: /\.(mp4|webm|mov)$/i.test(u), trusted: true })), 1, "Test")
            if (Session.state === "signedIn" && root.arg("ask").length > 0) columnBuilder.describe(root.arg("ask"))
            if (Session.state === "signedIn" && root.arg("switchdecks").length > 0) Qt.callLater(() => root.startSwitchTest())
            // Test hook: start with another column active (screenshots).
            if (Session.state === "signedIn" && root.arg("column").length > 0) root.activeColumn = parseInt(root.arg("column"))
            if (Session.state === "signedIn" && root.arg("focus") === "1") root.focusMode = true
            if (Session.state === "signedIn" && root.arg("open") === "zap") zapHookTimer.start()
            if (Session.state === "signedIn" && root.arg("open") === "json") jsonHookTimer.start()
            if (Session.state === "signedIn" && root.arg("open") === "refine") refineHookTimer.start()
            // Test hook: a dashboard deck from a request ("--dashboard=searches trending").
            if (Session.state === "signedIn" && root.arg("dashboard").length > 0) dashboardHookTimer.start()
            // Test hook: open a custom column spec (JSON) in the detail column.
            if (Session.state === "signedIn" && root.arg("spec").length > 0) detail.stack = ["spec:" + root.arg("spec")]
            if (Session.state === "signedIn" && /^((profile|thread|article|search|dm|live|assistant):|bookmarks$|messages$|notifications$|assistant$|drafts$)/.test(root.arg("open"))) root.openLink(root.arg("open"))
            // Test hook: --open=compose with --type=… then --closeafter=ms closes
            // the composer (keeping a draft); --open=drafts lists them.
            if (Session.state === "signedIn" && root.arg("closeafter").length > 0) { closeAfter.interval = parseInt(root.arg("closeafter")); closeAfter.start() }
        }
    }
    // The active deck's columns, kept in step with Decks by id: a column
    // whose feed changed is recreated (fresh timeline); the rest stay put.
    ListModel { id: deckModel }
    readonly property var columns: deckModel
    readonly property var deckList: Decks.decksJson.length > 0 ? JSON.parse(Decks.decksJson) : []
    // Notifications: the bell jumps to your Notifications column if the deck
    // has one, else opens them in the side panel. Either way they're seen.
    function markNotificationsSeen() {
        for (const k in timelines) if (k.endsWith("|notifications") && k.indexOf("|as:") < 0) timelines[k].looked()
        Actions.sawNotifications()
    }
    function showNotifications() {
        let at = -1
        for (let i = 0; i < deckModel.count; i++) if (deckModel.get(i).key === "notifications") { at = i; break }
        if (at >= 0) { detail.close(); root.activeColumn = at } else detail.open("notifications")
        markNotificationsSeen()
    }
    // Recount from the local store now and then (cheap), and when signed in.
    Timer {
        interval: 20000; repeat: true; triggeredOnStart: true
        running: Session.state === "signedIn"
        onTriggered: Actions.checkNotifications()
    }
    // Columns' timelines outlive the deck view: switching decks only swaps
    // which columns are shown, so a deck you come back to is already loaded
    // (and kept current by its live subscriptions). The decks used most
    // recently keep theirs; older ones are let go.
    readonly property int keepDecks: 4
    property var timelines: ({})      // "columnId|key" -> Timeline
    property var scrollAt: ({})       // "columnId|key" -> first visible row
    property var recentDecks: []      // deck names, most recent first
    Component { id: timelineComponent; Timeline {} }
    // Saved accounts, for "Show as…" on columns.
    readonly property var savedAccounts: { try { return JSON.parse(Session.accountsJson || "[]") } catch (e) { return [] } }
    function accountName(hex) { const a = savedAccounts.find(x => x.pubkey === hex); return a ? (a.name || a.npub.slice(0, 12) + "…") : "another account" }
    function timelineFor(id, key) {
        if (key.startsWith("widget:")) return null
        const k = id + "|" + key
        let t = timelines[k]
        if (!t) {
            t = timelineComponent.createObject(root)
            t.open(key)
            timelines[k] = t
        }
        return t
    }
    function dropTimelines(keep) {
        for (const k in timelines) {
            if (keep && keep.has(k)) continue
            timelines[k].destroy()
            delete timelines[k]
            delete scrollAt[k]
        }
    }
    function noteDeckShown() {
        const deck = root.deckList[Decks.active]
        if (!deck) return
        recentDecks = [deck.name].concat(recentDecks.filter(n => n !== deck.name)).slice(0, keepDecks)
        const keep = new Set()
        root.deckList.filter(d => recentDecks.indexOf(d.name) >= 0)
            .forEach(d => d.columns.forEach(c => keep.add(c.id + "|" + c.key)))
        dropTimelines(keep)
    }
    // Test mode (--switchdecks): make a second deck, flip between the two
    // and log how long until every column shows rows again.
    property real switchStarted: 0
    property int switchesLeft: 0
    Timer {
        id: switchFlip; interval: 4000; repeat: true
        onTriggered: {
            if (root.switchesLeft-- <= 0) { stop(); return }
            if (root.deckList.length < 2) {
                Decks.addDashboard("Content", JSON.stringify([{ feed: "hashtag:nostr", title: "#nostr", subtitle: "" },
                                                              { feed: "articles", title: "Articles", subtitle: "" }]))
                return
            }
            root.switchStarted = Date.now()
            Decks.setActive(Decks.active === 0 ? 1 : 0)
            switchWatch.restart()
        }
    }
    Timer {
        id: switchWatch; interval: 5; repeat: true
        onTriggered: {
            let ready = deckModel.count > 0
            for (let i = 0; i < deckModel.count && ready; i++) {
                const it = deck.itemAtIndex(i)
                if (!it) { ready = false; break }
                if (!deckModel.get(i).key.startsWith("widget:") && (!it.listView || it.listView.count === 0)) ready = false
            }
            const ms = Date.now() - root.switchStarted
            if (ready || ms > 8000) {
                stop()
                console.log("deck switch to " + (root.deckList[Decks.active] || {}).name + ": rows shown after " + ms + " ms" + (ready ? "" : " (timed out)"))
            }
        }
    }
    function startSwitchTest() {
        root.switchesLeft = 7
        switchFlip.start()
    }
    function syncDeck() {
        const deck = root.deckList[Decks.active]
        const want = deck ? deck.columns : []
        for (let i = deckModel.count - 1; i >= 0; i--) {
            const id = deckModel.get(i).columnId
            const w = want.find(c => c.id === id)
            if (!w || w.key !== deckModel.get(i).key) deckModel.remove(i)
        }
        want.forEach((c, i) => {
            const row = { columnId: c.id, colTitle: c.title, colSubtitle: c.subtitle, key: c.key, shareable: c.shareable,
                          shared: c.shared, imported: c.imported, synced: c.synced, held: c.held || "",
                          account: c.account || "", pinnable: !!c.pinnable }
            let at = -1
            for (let j = 0; j < deckModel.count; j++) if (deckModel.get(j).columnId === c.id) at = j
            if (at < 0) deckModel.insert(i, row)
            else {
                if (at !== i) deckModel.move(at, i, 1)
                deckModel.set(i, row)
            }
        })
        root.activeColumn = Math.min(root.activeColumn, Math.max(0, deckModel.count - 1))
        root.noteDeckShown()
    }
    Connections {
        target: Decks
        function onChanged() {
            root.syncDeck()
            if (root.arg("open") === "editcolumn" && !columnBuilder.visible && deckModel.count > 0) columnBuilder.edit(deckModel.get(0).columnId)
        }
    }
    Connections {
        target: Decks
        function onShared(ok, text) {
            if (ok) shareDialog.show(text)
            else Actions.notify("Couldn't share: " + text)
        }
    }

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
            decks: root.deckList
            currentDeck: Decks.active
            onDeckSelected: (i) => Decks.setActive(i)
            status: OmarchyTheme.themeName.length > 0 ? "theme: " + OmarchyTheme.themeName : ""
            onPaletteRequested: commandPalette.open()
            // Sending, or uploading with the composer closed.
            readonly property bool uploadingAway: Actions.uploading && !composer.visible
            sending: composer.sending || uploadingAway
            sendFailed: composer.failure.length > 0
            sendProgress: composer.sending ? Actions.progress : uploadingAway ? Actions.uploadStatus + " " + Actions.uploadName : ""
            sendFraction: uploadingAway ? Actions.uploadFraction : -1
            onSendOpened: composer.compose()
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: Skin.chrome === "workspaceBar" ? Skin.gap : 0
            spacing: Skin.gap

            Rail {
                id: rail
                Layout.fillHeight: true
                unread: inbox.unreadCount
                unreadNotifications: Actions.unreadNotifications
                // Sending, or uploading with the composer closed.
                readonly property bool uploadingAway: Actions.uploading && !composer.visible
                sending: composer.sending || uploadingAway
                sendFailed: composer.failure.length > 0
                sendProgress: composer.sending ? Actions.progress : uploadingAway ? Actions.uploadStatus + " " + Actions.uploadName : ""
                sendFraction: uploadingAway ? Actions.uploadFraction : -1
                visible: Skin.chrome !== "workspaceBar"
                lenoreShown: lenore.visible
                decks: root.deckList
                currentDeck: Decks.active
                // Test hook: --open=decks unfolds them.
                decksOpen: root.arg("open") === "decks"
                onDeckSelected: (index) => Decks.setActive(index)
                onDeckMenuRequested: deckMenu.popup()
                onNavigate: (target) => {
                    if (target === "compose") composer.compose()
                    else if (target === "assistant") lenore.toggle()
                    else if (target === "settings") settingsPanel.open()
                    else if (target === "profile") detail.open("nostr:" + Session.npub)
                    else if (target === "search") searchBox.open()
                    else if (target === "bookmarks") detail.open("bookmarks")
                    else if (target === "drafts") detail.open("drafts")
                    else if (target === "messages") detail.open("messages")
                    else if (target === "notifications") root.showNotifications()
                }
            }

            ListView {
                id: deck
                // Theatre mode (a stream or room) takes the deck's place.
                visible: !detail.theatre
                // Built once signed in; rebuilt (fresh timelines) when you switch accounts.
                property string account: Session.state === "signedIn" ? Session.npub : ""
                onAccountChanged: { deckModel.clear(); root.dropTimelines(null); root.recentDecks = []; if (account.length > 0) Decks.reload() }
                Layout.fillWidth: true
                Layout.fillHeight: true
                orientation: ListView.Horizontal
                spacing: Skin.gap
                clip: true
                model: deckModel
                // Keep every column alive (and subscribed) even when scrolled out of view.
                cacheBuffer: 100000
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: root.activeColumn
                highlightFollowsCurrentItem: true
                highlightMoveDuration: 150
                // Focus mode: the current column centred, the others hidden.
                interactive: !root.focusMode
                function centreFocused() {
                    if (!root.focusMode || count === 0) return
                    forceLayout()
                    positionViewAtIndex(root.activeColumn, ListView.Center)
                }
                Connections {
                    target: root
                    function onFocusModeChanged() { Qt.callLater(deck.centreFocused) }
                    function onActiveColumnChanged() { Qt.callLater(deck.centreFocused) }
                }
                onWidthChanged: Qt.callLater(centreFocused)
                onCountChanged: Qt.callLater(centreFocused)

                footer: Item {
                    width: deckModel.count > 0 ? 64 : deck.width
                    height: deck.height
                    Column {
                        anchors.centerIn: parent
                        spacing: 10
                        visible: !root.focusMode
                        IconButton { anchors.horizontalCenter: parent.horizontalCenter; iconPath: Icons.plus; label: "Add a column (a)"; onClicked: columnBuilder.create() }
                        Text {
                            textFormat: Text.PlainText
                            visible: deckModel.count === 0 && Decks.loaded
                            text: "This deck is empty. Add a column."
                            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 14
                        }
                    }
                }
                delegate: DeckColumn {
                    id: col
                    required property int index
                    required property string columnId
                    required property string colTitle
                    required property string colSubtitle
                    required property string key
                    required property bool shareable
                    required property bool shared
                    required property bool imported
                    required property bool synced
                    /// Relays the author's newer version adds (it waits for you).
                    required property string held
                    required property string account
                    required property bool pinnable
                    width: root.focusMode ? root.focusWidth : 380
                    height: ListView.view.height
                    // Hidden (not just transparent) so it takes no clicks.
                    visible: !root.focusMode || active
                    inView: x + width > deck.contentX && x < deck.contentX + deck.width
                    title: colTitle
                    subtitle: account.length > 0 ? "As " + root.accountName(account) + (colSubtitle.length > 0 ? " · " + colSubtitle : "") : colSubtitle
                    active: index === root.activeColumn
                    readonly property string cacheKey: columnId + "|" + key
                    model: root.timelineFor(columnId, key)
                    // Back on this deck: pick up where you were.
                    Component.onCompleted: {
                        const at = root.scrollAt[cacheKey]
                        if (at !== undefined && at > 0) Qt.callLater(() => { if (col.listView) col.listView.positionViewAtIndex(at, ListView.Beginning) })
                    }
                    Component.onDestruction: {
                        if (!col.listView || !root.timelines[cacheKey]) return
                        const lv = col.listView
                        const at = lv.indexAt(10, lv.contentY + 10)
                        root.scrollAt[cacheKey] = at
                    }
                    // Widgets draw their own body instead of a timeline.
                    body: col.key.startsWith("widget:") ? widgetBody : null
                    Component {
                        id: widgetBody
                        WidgetView { kind: col.key.slice(7); onLinkActivated: (link) => root.openLink(link) }
                    }
                    onReplyRequested: (note) => composer.replyToNote(note)
                    onLinkActivated: (link) => root.openLink(link)
                    notices: key === "notifications" || key.endsWith("|notifications")
                    onLooked: { model.looked(); Actions.checkNotifications() }
                    needsTrustr: account.length === 0 && key.indexOf('"$trustr"') >= 0 && root.trustrOff
                    onOpenTrust: { settingsPanel.it().tab = "trust"; settingsPanel.open() }
                    titleActions: Component {
                        IconButton {
                            iconPath: "M5 12h.01M12 12h.01M19 12h.01"
                            label: "Column options"
                            onClicked: columnMenu.popup()
                            PopMenu {
                                id: columnMenu
                                PopItem { text: "Edit…"; enabled: col.shareable; onTriggered: columnBuilder.edit(col.columnId) }
                                PopItem { text: "✦ Refine…"; enabled: col.shareable; onTriggered: refineDialog.refine(col.columnId, col.title) }
                                PopItem {
                                    text: "Undo refine"
                                    visible: root.refineUndo[col.columnId] !== undefined
                                    height: visible ? implicitHeight : 0
                                    onTriggered: root.undoRefine(col.columnId)
                                }
                                PopItem { text: col.shared ? "Share again (update)" : "Share…"; enabled: col.shareable
                                    onTriggered: shareConfirm.ask(
                                        col.shared ? "Update the shared copy of “" + col.title + "”?" : "Share “" + col.title + "” publicly?",
                                        "This publishes the column's settings as a public Nostr event anyone can import. “People I follow” is shared as a rule, not as your list.",
                                        col.shared ? "Update" : "Share", "", () => Decks.shareColumn(col.columnId)) }
                                PopItem { visible: col.held.length > 0; height: visible ? implicitHeight : 0
                                    text: "Review the author's update…"
                                    onTriggered: shareConfirm.ask(
                                        "Take the author's update to “" + col.title + "”?",
                                        "The newer version of this column reads from relays your copy doesn't: " + col.held + ". Those relays will see your address and what the column asks them for.",
                                        "Update", "", () => Decks.acceptColumnUpdate(col.columnId)) }
                                PopItem { visible: col.imported; height: visible ? implicitHeight : 0
                                    text: col.synced ? "Stop syncing with the author" : "Keep in sync with the author"
                                    onTriggered: Decks.setKeepInSync(col.columnId, !col.synced) }
                                PopSeparator {}
                                // Show this column as another saved account (its
                                // follows and notifications; you still act as yourself).
                                Instantiator {
                                    model: col.pinnable && root.savedAccounts.length > 1 ? root.savedAccounts : []
                                    delegate: PopItem {
                                        required property var modelData
                                        text: "Show as " + (modelData.name || modelData.npub.slice(0, 12) + "…") + (modelData.active ? " (active)" : "")
                                        checkable: true
                                        checked: col.account === modelData.pubkey || (col.account.length === 0 && modelData.active)
                                        onTriggered: Decks.setColumnAccount(col.columnId, modelData.active ? "" : modelData.pubkey)
                                    }
                                    onObjectAdded: (i, item) => columnMenu.insertItem(i, item)
                                    onObjectRemoved: (i, item) => columnMenu.removeItem(item)
                                }
                                PopItem { text: "Move left"; enabled: col.index > 0; onTriggered: Decks.moveColumn(col.columnId, -1) }
                                PopItem { text: "Move right"; enabled: col.index < deckModel.count - 1; onTriggered: Decks.moveColumn(col.columnId, 1) }
                                PopSeparator {}
                                PopItem { danger: true; text: "Delete column…"
                                    onTriggered: deleteConfirm.ask("Delete “" + col.title + "”?",
                                        "The column is removed from this deck. Its posts stay on Nostr.",
                                        "Delete", col.shared ? "Also delete the shared copy (asks relays to remove it)" : "",
                                        (unshare) => Decks.removeColumn(col.columnId, unshare)) }
                            }
                        }
                    }
                }
            }

            DetailColumn {
                id: detail
                Layout.fillHeight: true
                Layout.fillWidth: theatre
                Layout.preferredWidth: implicitWidth
                // What the deck and this column have between them.
                room: parent.width - rail.width - (lenore.visible ? lenore.width : 0) - 3 * Skin.gap
                onReplyRequested: (note) => composer.replyToNote(note)
                onLinkActivated: (link) => root.openLink(link)
            }

            LenoreColumn {
                id: lenore
                visible: shown && Session.state === "signedIn"
                Layout.fillHeight: true
                Layout.preferredWidth: visible ? implicitWidth : 0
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
                textFormat: Text.PlainText
                anchors.verticalCenter: parent.verticalCenter
                x: 14
                text: "j/k move    h/l column    n new    / search    r reply    f react    z zap    b repost    ctrl+k ask Lenore    ctrl+, settings"
                color: Skin.textMuted
                font.family: Skin.monoFont
                font.pixelSize: 11
            }
        }
    }

    // Links from outside (a browser, a chat): kept until you're signed in.
    property string linkWaiting: ""
    LinkInbox {
        id: linkInbox
        onArrived: (link) => {
            root.linkWaiting = link
            root.openWaitingLink()
            if (root.visibility === Window.Minimized) root.showNormal()
            root.raise()
            root.requestActivate()
        }
    }
    // Alerts on the desktop, while this window isn't the one you're using.
    Binding { target: root; property: "lookingHere"; value: Qt.application.state === Qt.ApplicationActive }
    property bool lookingHere: false
    onLookingHereChanged: Alerts.looking(lookingHere)
    Connections {
        target: Session
        function onChanged() { if (Session.state === "signedIn") Alerts.start() }
    }
    Connections {
        target: Alerts
        function onArrived() { Actions.checkNotifications() }
        function onClicked(link) {
            root.openLink(link)
            if (root.visibility === Window.Minimized) root.showNormal()
            root.raise()
            root.requestActivate()
        }
    }
    function openWaitingLink() {
        if (linkWaiting.length === 0 || Session.state !== "signedIn") return
        const link = linkWaiting
        linkWaiting = ""
        openLink(link)
    }

    // Links from note content. nostr:, njump and hashtag: stay in the app.
    function openLink(link) {
        if (link === "assistant") { lenore.show(); return }
        if (link.startsWith("assistant:")) { lenore.ask(link.slice(10)); return }
        if (link.startsWith("nostr:") || link.startsWith("hashtag:")
            || link.startsWith("profile:") || link.startsWith("thread:") || link.startsWith("article:") || link.startsWith("search:") || link.startsWith("dm:") || link.startsWith("live:") || link.startsWith("assistant")
            || link === "bookmarks" || link === "messages" || link === "drafts" || link === "notifications") detail.open(link)
        // njump and live stream pages open here too; others in your browser.
        else if (link.startsWith("https://") || link.startsWith("http://")) detail.open(link)
    }

    CommandPalette {
        id: commandPalette
        openLinkWith: (link) => root.openLink(link.startsWith("nostr:") ? link : "nostr:" + link)
        searchWith: (q) => detail.open("search:" + q)
        // The assistant arrives with the feed compiler; until then, search.
        askWith: (q) => root.askAssistant(q)
        commands: {
            const cur = deckModel.count > 0 ? deckModel.get(Math.min(root.activeColumn, deckModel.count - 1)) : null
            const list = [
                { label: "Write a note", key: "n", run: () => composer.compose() },
                { label: "Write an article", key: "", run: () => { articleEditor.startNew(); articleEditor.open() } },
                { label: "Note drafts", key: "", run: () => detail.open("drafts") },
                { label: "Article drafts", key: "", run: () => { articleEditor.it().showDrafts = true; articleEditor.open() } },
                { label: "Add a column", key: "a", run: () => columnBuilder.create() },
                { label: root.focusMode ? "Show all columns" : "Focus on this column", key: "Shift+F", run: () => root.focusMode = !root.focusMode },
                { label: "New dashboard (a deck of widgets)", key: "", run: () => root.addDashboard("") },
                { label: "Start an audio room", key: "", run: () => startRoom.open() },
                { label: "Import a column", key: "", run: () => columnBuilder.startImport("") },
                { label: "Search", key: "/", run: () => searchBox.open() },
                { label: lenore.shown ? "Hide Lenore" : "Show Lenore", key: "", run: () => lenore.toggle() },
                { label: "Bookmarks", key: "", run: () => detail.open("bookmarks") },
                { label: "My profile", key: "", run: () => detail.open("nostr:" + Session.npub) },
                { label: "See my web of trust", key: "", run: () => constellation.open() },
                { label: "Settings", key: "Ctrl+,", run: () => settingsPanel.open() },
                { label: "New deck", key: "", run: () => prompt.ask("New deck", "", "Create", (name) => Decks.addDeck(name)) },
                { label: "Rename this deck", key: "", run: () => { const d = root.deckList[Decks.active]; prompt.ask("Rename deck", d ? d.name : "", "Rename", (n) => Decks.renameDeck(Decks.active, n)) } },
                { label: "Change this deck's icon", key: "", run: () => deckIcon.ask(root.deckList[Decks.active]) }
            ]
            if (cur) {
                if (cur.shareable) list.push({ label: "Edit column “" + cur.colTitle + "”", key: "e", run: () => columnBuilder.edit(cur.columnId) })
                if (cur.shareable) list.push({ label: "Share column “" + cur.colTitle + "”", key: "", run: () => Decks.shareColumn(cur.columnId) })
                list.push({ label: "Move column “" + cur.colTitle + "” left", key: "", run: () => Decks.moveColumn(cur.columnId, -1) })
                list.push({ label: "Move column “" + cur.colTitle + "” right", key: "", run: () => Decks.moveColumn(cur.columnId, 1) })
                list.push({ label: "Delete column “" + cur.colTitle + "”", key: "", run: () => deleteConfirm.ask("Delete “" + cur.colTitle + "”?",
                    "The column is removed from this deck.", "Delete", cur.shared ? "Also delete the shared copy" : "", (u) => Decks.removeColumn(cur.columnId, u)) })
            }
            root.deckList.forEach((d, i) => { if (i !== Decks.active) list.push({ label: "Go to deck " + d.name, key: "", run: () => Decks.setActive(i) }) })
            Skin.available.forEach(n => { if (n !== Skin.active) list.push({ label: "Use the " + n.charAt(0).toUpperCase() + n.slice(1) + " skin", key: "", run: () => Skin.use(n) }) })
            return list
        }
    }
    // Free text in the palette: build a column from it (when an assistant is set up).
    function askAssistant(q) {
        if (/\bdashboard\b/i.test(q)) addDashboard(q)
        else if (Decks.assistant.length === 0) detail.open("search:" + q)
        else if (/\b(column|feed)\b/i.test(q)) columnBuilder.describe(q)
        else lenore.ask(q)
    }
    /// A deck of widgets: the ones a request mentions, or all of them,
    /// then your notifications.
    function addDashboard(q) {
        const want = {
            summary: /summar|happened|digest|overnight|catch/i, people: /people|follow|who/i,
            live: /live|stream|room|nests/i, trending: /trend|popular|hot/i,
            stats: /stat|week|zap|engagement|numbers/i, readlater: /read|bookmark|article/i,
            searches: /search|keyword|watch/i
        }
        let picked = Widgets.kinds.filter(k => want[k.key].test(q || ""))
        if (picked.length === 0) picked = Widgets.kinds
        const cols = picked.map(k => ({ feed: "widget:" + k.key, title: k.title, subtitle: k.subtitle }))
        cols.push({ feed: "notifications", title: "Notifications", subtitle: "Replies, mentions, zaps" })
        const name = /morning/i.test(q || "") ? "Morning" : /evening|night/i.test(q || "") ? "Evening" : "Dashboard"
        Decks.addDashboard(name, JSON.stringify(cols))
        Actions.notify("Added the “" + name + "” deck")
    }
    SearchBox { id: searchBox; onOpenSpec: (spec) => detail.open(spec) }
    ReportDialog { id: reportDialog }
    ZapDialog { id: zapDialog }
    // Test hook: decks load first, then the dashboard is added.
    Timer { id: dashTimer; interval: 2500; onTriggered: root.addDashboard(root.arg("dash") || "") }
    // Counts unread conversations for the rail, and keeps messages coming in
    // the background once you've used Messages on this account.
    Messages { id: inbox; property string startedFor: "" }
    Connections {
        target: Session
        function onChanged() {
            if (Session.state === "signedIn" && inbox.startedFor !== Session.npub) {
                inbox.startedFor = Session.npub
                inbox.start()
            }
        }
    }
    // Used by note and profile menus.
    function openReport(pubkey, eventId, name) { reportDialog.openFor(pubkey, eventId, name) }
    function openZap(pubkey, eventId, name) { zapDialog.openFor(pubkey, eventId, name) }
    /// Open a note draft (from the Drafts list) in the composer.
    function openNoteDraft(d) { composer.openDraft(d) }
    Timer { id: closeAfter; onTriggered: { if (root.arg("postafter") === "1") { composer.send(); return } composer.close(); if (root.arg("composeagain").length > 0) composeAgain.start() } }
    // Test hook: --composeagain=1 starts another note after closing one
    // (--tap=drafts also opens the composer's drafts list).
    Timer { id: composeAgain; interval: 1500
        onTriggered: { composer.compose(); composer.testType("a second thought"); if (root.arg("tap") === "drafts") composer.testDrafts() } }
    /// Delete one of your own posts, after saying what deleting can and can't do.
    function confirmDelete(eventId, what) {
        deleteConfirm.ask("Delete this " + what + "?",
            "Nevermore removes it here and asks your relays, and the relays it was seen on, to delete it. There's no guarantee: some relays and apps may keep a copy.",
            "Delete", "", () => Actions.deleteEvent(eventId))
    }
    /// Write a note that quotes a stream, room or other address (naddr1…).
    function quoteAddress(naddr, title, author) { composer.quoteAddress(naddr, title, author) }
    function openQuote(eventId, pubkey, author, text) { composer.quoteNote(eventId, pubkey, author, text) }
    function importColumn(link) { columnBuilder.startImport(link) }
    function copyText(text) { clip.text = text; clip.selectAll(); clip.copy(); Actions.notify("Copied") }
    TextEdit { id: clip; visible: false }
    Composer {
        id: composer
        onArticleRequested: (text) => articleEditor.startWith(text)
        onRoomRequested: (text) => startRoom.openWith(text)
    }
    // The largest dialogs (Settings, the article editor, the column
    // builder: some three thousand lines between them) are built when first
    // opened, not at launch. Each stands behind a small object with the
    // same name and the functions the rest of the window calls.
    Loader { id: columnBuilderLoader; active: false; sourceComponent: ColumnBuilder {} }
    QtObject {
        id: columnBuilder
        readonly property bool visible: !!columnBuilderLoader.item && columnBuilderLoader.item.visible
        function it() { columnBuilderLoader.active = true; return columnBuilderLoader.item }
        function create() { it().create() }
        function edit(id) { it().edit(id) }
        function startImport(link) { it().startImport(link) }
        function update(change) { it().update(change) }
        function describe(q) { it().describe(q) }
    }
    PromptDialog { id: prompt }
    // Test hook (--gallery=url,url…): the large viewer with several items.
    ImageViewer { id: testGallery }
    Timer { id: settingsEndTimer; interval: 3000; onTriggered: settingsPanel.testScrollToEnd() }
    Timer { id: emojiTimer; interval: 800; onTriggered: composer.testEmoji() }
    // Test hook (--open=addcolumn --who=ranking --pick=<n>): choose one.
    Timer { id: pickLater; interval: 5000; onTriggered: { const b = columnBuilder.it(); const r = b.rankings[Number(root.arg("pick"))]; if (r) b.pickRanking(0, r) } }
    // Test hook (--open=quote): quote the first note once the feed has loaded.
    Timer { id: quoteTimer; interval: 4000; onTriggered: { const n = root.selectedNote(); if (n) root.openQuote(n.id, n.pubkey, n.author, n.content) } }
    Timer { id: gifTimer; interval: 800; onTriggered: { composer.pickGif(); if (root.arg("query").length > 0) Actions.searchGifs(root.arg("query")) } }
    // Test hook (--open=reply): reply to the first note once the feed has loaded.
    Timer { id: replyTimer; interval: 4000; onTriggered: {
        const n = root.selectedNote(); if (!n) return
        composer.replyToNote(n)
        if (root.arg("pow").length > 0) composer.testSend("test reply with proof of work", parseInt(root.arg("pow")))
        if (root.arg("cancel-after").length > 0) { cancelTimer.interval = parseInt(root.arg("cancel-after")); cancelTimer.start() }
    } }
    // Test hook (--attach=<path>, throwaway runs only): open the composer and
    // upload a file, logging its progress.
    Timer { id: attachTimer; interval: 5000; running: root.arg("attach").length > 0 && Qt.application.arguments.indexOf("--ephemeral") >= 0
        onTriggered: { composer.compose(); Actions.attach(JSON.stringify(["file://" + root.arg("attach")])) } }
    Connections { target: Actions; enabled: root.arg("attach").length > 0
        function onChanged() { if (Actions.uploading) console.info("upload", Actions.uploadName, Actions.uploadStatus, Actions.uploadFraction.toFixed(2)) } }
    // Test hook: stop the background send (it then shows as failed on the rail).
    Timer { id: cancelTimer; onTriggered: if (Qt.application.arguments.indexOf("--ephemeral") >= 0) Actions.cancel() }
    // Settings › Lenore saved: which program Lenore runs on may have changed.
    Connections { target: Actions; function onPrefsChanged() { Decks.refreshAssistant() } }
    Connections { target: Actions; enabled: root.arg("pow").length > 0
        function onChanged() { console.warn("TEST notice:", Actions.notice, "progress:", Actions.progress, "busy:", Actions.busy) } }
    PopMenu {
        id: deckMenu
        // The decks themselves are on the rail, under Decks.
        PopItem { text: "Add a column…"; onTriggered: columnBuilder.create() }
        PopItem { text: "New deck…"; onTriggered: prompt.ask("New deck", "", "Create", (name) => Decks.addDeck(name)) }
        PopItem { text: "Rename this deck…"
            onTriggered: { const d = root.deckList[Decks.active]; prompt.ask("Rename deck", d ? d.name : "", "Rename", (name) => Decks.renameDeck(Decks.active, name)) } }
        PopItem { text: "Change icon…"; onTriggered: deckIcon.ask(root.deckList[Decks.active]) }
        PopItem { danger: true; text: "Delete this deck…"; enabled: root.deckList.length > 1
            onTriggered: { const d = root.deckList[Decks.active]; deleteConfirm.ask("Delete the “" + (d ? d.name : "") + "” deck?",
                "Its columns are removed. Columns you shared stay shared.", "Delete", "", () => Decks.removeDeck(Decks.active)) } }
    }
    DeckIconPicker { id: deckIcon }
    // Test hooks: --open=deckicon[:emoji] picks one; --deckicons=a,b,… makes a deck with each.
    Timer { interval: 700; repeat: true; running: root.arg("deckicons").length > 0 && Decks.loaded
        onTriggered: {
            const want = root.arg("deckicons").split(","), names = ["Music", "Rust dev", "Raven watch", "Bitcoin", "News"]
            const at = want.findIndex((w, i) => !root.deckList[i + 1] || root.deckList[i + 1].icon !== w)
            if (at < 0) stop()
            else if (!root.deckList[at + 1]) Decks.addDeck(names[at % names.length])
            else Decks.setDeckIcon(root.deckList[at + 1].id, want[at])
        } }
    Timer { interval: 2500; running: root.arg("open").startsWith("deckicon") && Decks.loaded
        onTriggered: { deckIcon.ask(root.deckList[Decks.active]); if (root.arg("open").endsWith(":emoji")) deckIcon.show("emoji") } }
    ConfirmDialog { id: deleteConfirm }
    SignConfirmDialog {}
    // Undo for ✦ Refine: each column's form before its last refine (this
    // session only).
    property var refineUndo: ({})
    function undoRefine(id) {
        const previous = refineUndo[id]
        if (previous === undefined) return
        Decks.saveForm(id, previous)
        const u = Object.assign({}, refineUndo); delete u[id]; refineUndo = u
    }
    JsonDialog { id: jsonDialog }
    function showJson(id) { jsonDialog.show(id) }
    RefineDialog {
        id: refineDialog
        onApplied: (id, previous) => { const u = Object.assign({}, root.refineUndo); u[id] = previous; root.refineUndo = u }
    }
    WelcomePrompt { ask: (q) => root.askAssistant(q) }
    ConfirmDialog { id: shareConfirm; danger: false }
    ShareDialog { id: shareDialog }
    Notice { anchors.horizontalCenter: parent.horizontalCenter; anchors.bottom: parent.bottom; anchors.bottomMargin: 44; z: 5 }
    Loader { id: articleEditorLoader; active: false; sourceComponent: ArticleEditor { onOpenArticle: (spec) => detail.open("article:" + spec) } }
    QtObject {
        id: articleEditor
        readonly property bool visible: !!articleEditorLoader.item && articleEditorLoader.item.visible
        function it() { articleEditorLoader.active = true; return articleEditorLoader.item }
        function open() { it().open() }
        function startNew() { it().startNew() }
        function startWith(text) { it().startWith(text) }
        function editArticle(spec) { it().editArticle(spec) }
    }
    function editArticle(spec) { articleEditor.editArticle(spec) }
    // Test hook (--ephemeral only): --autoscroll=<seconds> scrolls the first
    // column down without stopping, then prints frame times and row count.
    Timer {
        id: autoScroll
        property real started: 0
        property var frames: []
        property real last: 0
        interval: 16; repeat: true
        running: root.arg("autoscroll").length > 0 && deckModel.count > 0
        onTriggered: {
            const col = deck.itemAtIndex(0)
            if (!col || !col.listView) return
            const now = Date.now()
            if (started === 0) { started = now; last = now }
            const lv = col.listView
            lv.contentY = Math.min(lv.contentY + 600, Math.max(0, lv.contentHeight - lv.height))
            if (now - started > parseInt(root.arg("autoscroll")) * 1000) {
                running = false
                const f = frameMeter.gaps.slice().sort((a, b) => a - b)
                console.warn("autoscroll: rows=" + lv.count + " frames=" + f.length
                    + " p50=" + f[Math.floor(f.length / 2)] + "ms p95=" + f[Math.floor(f.length * 0.95)] + "ms max=" + f[f.length - 1] + "ms over33=" + f.filter(x => x > 33).length)
                Qt.quit()
            }
        }
    }
    FrameAnimation {
        id: frameMeter
        property var gaps: []
        running: autoScroll.running && autoScroll.started > 0
        onTriggered: gaps.push(Math.round(frameTime * 1000))
    }
    StartRoomDialog { id: startRoom; onStarted: (address) => detail.open("live:" + address) }
    Loader { id: settingsLoader; active: false; sourceComponent: SettingsPanel { onAddAccountRequested: root.addingAccount = true; onOpenProfile: (hex) => detail.open("profile:" + hex); onOpenConstellation: constellation.open() } }
    Loader { id: constellationLoader; active: false; sourceComponent: ConstellationView { onOpenProfile: (hex) => detail.open("profile:" + hex); onPost: (file, text) => composer.composeWith(file, text) } }
    QtObject {
        id: constellation
        readonly property bool visible: !!constellationLoader.item && constellationLoader.item.visible
        function it() { constellationLoader.active = true; return constellationLoader.item }
        function open() { it().open() }
    }
    QtObject {
        id: settingsPanel
        readonly property bool visible: !!settingsLoader.item && settingsLoader.item.visible
        function it() { settingsLoader.active = true; return settingsLoader.item }
        function open() { it().open() }
        function startMigration(key) { it().startMigration(key) }
        function testScrollToEnd() { it().testScrollToEnd() }
    }

    // Developer flags: --skin=<name> forces a skin for this run (not saved);
    // --screenshot=<path> saves the window after the first columns load, then quits.
    // Every flag but --skin works only with --ephemeral (a throwaway profile),
    // so a crafted launcher can't send files or open things in your account.
    readonly property bool testMode: Qt.application.arguments.indexOf("--ephemeral") >= 0
    function arg(name) {
        if (name !== "skin" && !testMode) return ""
        const prefix = "--" + name + "="
        const a = Qt.application.arguments.find(x => x.startsWith(prefix))
        return a ? a.substring(prefix.length) : ""
    }
    Component.onCompleted: {
        linkInbox.start()
        // Tooltips often carry other people's text (a link, a GIF's title):
        // the one shared tooltip shows it as plain text, never as markup
        // (which could style a fake destination or fetch an image on hover).
        ToolTip.toolTip.contentItem.textFormat = Text.PlainText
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
    Shortcut { sequence: "l"; enabled: root.keysLive; onActivated: root.activeColumn = Math.min(root.activeColumn + 1, deckModel.count - 1) }
    Shortcut { sequence: "h"; enabled: root.keysLive; onActivated: root.activeColumn = Math.max(root.activeColumn - 1, 0) }
    Shortcut { sequence: "j"; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c) c.next() } }
    Shortcut { sequence: "k"; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c) c.previous() } }
    Shortcut { sequences: ["g", "Home"]; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c && c.scrollToTop) c.scrollToTop() } }
    // Note actions on the selected note.
    readonly property bool keysLive: Session.state === "signedIn" && !commandPalette.visible && !composer.visible && !settingsPanel.visible && !constellation.visible && !articleEditor.visible && !searchBox.visible && !columnBuilder.visible
    function selectedNote() { const c = root.columnAt(root.activeColumn); return c ? c.currentNote() : null }
    // Test hook (--open=zap): the zap dialog for the selected note.
    Timer { id: dashboardHookTimer; interval: 2500; onTriggered: {
        if (root.arg("savedsearch").length > 0) {
            const f = JSON.parse(Decks.presetForm("search")); f.title = "Search: " + root.arg("savedsearch")
            f.sources[0].search = root.arg("savedsearch"); Decks.saveForm("", JSON.stringify(f))
        }
        dashboardSecondTimer.start()
    } }
    Timer { id: dashboardSecondTimer; interval: 1500; onTriggered: root.addDashboard(root.arg("dashboard")) }
    // Test hook: ✦ Refine on the first column with a sample answer.
    Timer { id: refineHookTimer; interval: 3000; onTriggered: {
        if (deckModel.count === 0) return
        const c = deckModel.get(0)
        refineDialog.refine(c.columnId, c.colTitle)
        const f = JSON.parse(JSON.stringify(refineDialog.before))
        f.sort = "top"; f.media_only = true; f.exclude = "meme"
        refineDialog.after = f
        refineDialog.explanation = "Sorted by engagement, pictures and videos only, and posts mentioning memes left out."
        if (root.arg("refine") === "apply") refineApplyTimer.start()
    } }
    Timer { id: refineApplyTimer; interval: 1500; onTriggered: { refineDialog.apply(); if (root.arg("undo") === "1") refineUndoTimer.start() } }
    Timer { id: refineUndoTimer; interval: 3000; onTriggered: root.undoRefine(deckModel.get(0).columnId) }
    Timer { id: jsonHookTimer; interval: 4000; onTriggered: { const n = root.selectedNote(); if (n) root.showJson(n.id) } }
    Timer { id: zapHookTimer; interval: 4000; onTriggered: { const n = root.selectedNote(); if (n) root.openZap(n.pubkey, n.id, n.author) } }
    Shortcut { sequence: "n"; enabled: root.keysLive; onActivated: composer.compose() }
    Shortcut { sequence: "Shift+F"; enabled: root.keysLive && deckModel.count > 0; onActivated: root.focusMode = !root.focusMode }
    Shortcut { sequence: "a"; enabled: root.keysLive; onActivated: columnBuilder.create() }
    Shortcut { sequence: "e"; enabled: root.keysLive; onActivated: { const c = deckModel.get(root.activeColumn); if (c && c.shareable) columnBuilder.edit(c.columnId) } }
    Shortcut { sequence: "Ctrl+Tab"; enabled: root.keysLive && root.deckList.length > 1; onActivated: Decks.setActive((Decks.active + 1) % root.deckList.length) }
    Shortcut { sequence: "/"; enabled: root.keysLive; onActivated: searchBox.open() }
    Shortcut { sequence: "r"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) composer.replyToNote(n) } }
    Shortcut { sequence: "f"; enabled: root.keysLive; onActivated: { const c = root.columnAt(root.activeColumn); if (c && !c.reactToCurrent()) { const n = root.selectedNote(); if (n) Actions.like(n.id) } } }
    Shortcut { sequence: "z"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) root.openZap(n.pubkey, n.id, n.author) } }
    Shortcut { sequence: "b"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) Actions.repost(n.id) } }
    Shortcut { sequence: "q"; enabled: root.keysLive; onActivated: { const n = root.selectedNote(); if (n) composer.quoteNote(n.id, n.pubkey || "", n.author, n.content) } }
    Shortcut { sequence: "Ctrl+,"; enabled: Session.state === "signedIn"; onActivated: settingsPanel.open() }
    Shortcut { sequence: "Ctrl+K"; onActivated: commandPalette.visible ? commandPalette.close() : commandPalette.open() }
    Shortcut { sequence: "Ctrl+Shift+S"; onActivated: Skin.cycle() }
}
