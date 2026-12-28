import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Settings: appearance, accounts, relays. Opens over the deck.
// (Not named "Settings": that would shadow QtCore.Settings, which Skin uses.)
Popup {
    id: settings
    signal addAccountRequested()
    signal openProfile(string hex)

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(900, parent.width - 48)
    height: Math.min(820, parent.height - 48)
    modal: true
    focus: true
    padding: 0
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }

    // Which section shows (the list on the left).
    property string tab: "appearance"
    /// Open the compromised-key steps for an old key.
    function startMigration(key) { tab = "compromised"; oldKeyField.text = key; migration.load(key) }
    // Test hook (--settingsend=1): scroll the tab to its end.
    function testScrollToEnd() { scroller.ScrollBar.vertical.position = 1 - scroller.ScrollBar.vertical.size }
    onTabChanged: { scroller.ScrollBar.vertical.position = 0; if (tab === "safety") Actions.refreshSafety(); if (tab === "relays") Session.loadRelayDetails(false); if (tab === "media") Actions.loadMediaCacheSize() }
    readonly property var tabs: [
        { key: "appearance", label: "Appearance" },
        { key: "account", label: "Account & sync" },
        { key: "posting", label: "Posting & alerts" },
        { key: "media", label: "Media" },
        { key: "relays", label: "Relays" },
        { key: "wallet", label: "Wallet" },
        { key: "safety", label: "Safety & spam" },
        { key: "compromised", label: "Compromised key" },
        { key: "assistant", label: "Lenore" },
        { key: "about", label: "About" }
    ]
    readonly property var about: JSON.parse(Actions.buildInfoJson())
    readonly property var trustr: Actions.trustrJson.length > 0 ? JSON.parse(Actions.trustrJson) : ({})
    readonly property var safety: Actions.safetyJson.length > 0 ? JSON.parse(Actions.safetyJson) : ({})
    property int auditShown: 20
    readonly property var accounts: JSON.parse(Session.accountsJson)
    readonly property var relays: JSON.parse(Session.relaysJson)

    onOpened: { if (tab === "media") Actions.loadMediaCacheSize(); if (tab === "safety") Actions.refreshSafety(); if (tab === "relays") Session.loadRelayDetails(false); Session.refreshSettings(); Actions.refreshBlossom(); Actions.refreshWallet() }
    // Relay status changes while the screen is open.
    Timer { interval: 2000; repeat: true; running: settings.opened; onTriggered: { Session.refreshSettings(); Actions.refreshBlossom() } }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    component SectionTitle: Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        Layout.topMargin: 8
        color: Skin.text
        font.family: Skin.displayFont
        font.pixelSize: Skin.titleSize - 4
        font.weight: Skin.titleWeight
        Accessible.role: Accessible.Heading
    }
    component Quiet: Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: Skin.bodySize - 1
    }
    component SmallButton: Button {
        id: b
        property bool danger: false
        contentItem: Text {
            textFormat: Text.PlainText; text: b.text; color: b.danger ? Skin.dangerText : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        background: Rectangle { implicitHeight: 34; implicitWidth: 84; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
            border.width: b.visualFocus ? 2 : 1; border.color: b.visualFocus ? Skin.link : (b.danger ? Skin.danger : Skin.line) }
    }

    // The app window (a Popup has no Window attached property of its own).
    readonly property var win: scroller.Window.window
    // NIP-11: what each relay says about itself, by URL.
    readonly property var relayDetails: JSON.parse(Session.relayDetailsJson || "{}")
    function detailsFor(url) {
        const u = (url || "").trim()
        return relayDetails[u] || relayDetails[u.replace(/\/+$/, "")] || relayDetails[u + "/"] || null
    }
    function hostOf(url) { const m = /^[a-z]+:\/\/([^/:]+)/i.exec(url || ""); return m ? m[1].toLowerCase() : "" }
    // A relay row: icon, name, badges; click to see the rest.
    component RelayRow: ColumnLayout {
        id: rr
        property string url: ""
        property string statusColor: ""       // a dot for connected relays
        property string note: ""              // e.g. "outbox · connected"
        property bool pending: false
        property string pendingText: ""
        property bool removable: false
        property string removeLabel: ""
        signal remove()
        readonly property var d: settings.detailsFor(url)
        // Test mode: --relayopen=1 starts rows expanded (screenshots).
        property bool open: settings.win && settings.win.arg ? settings.win.arg("relayopen").length > 0 : false
        Layout.fillWidth: true
        spacing: 4
        readonly property var badges: {
            if (!d) return []
            if (d.error && d.error.length > 0) return [{ t: "No info", tip: "No relay information: " + d.error, warn: true }]
            const b = []
            if (d.payment_required) b.push({ t: "Paid", tip: "Only paying members can use it", warn: true })
            if (d.auth_required) b.push({ t: "Auth", tip: "Asks you to sign in (NIP-42) before use", warn: true })
            if (d.restricted_writes) b.push({ t: "Restricted", tip: "Only some people can post here", warn: true })
            if (d.supported_nips.indexOf(50) >= 0) b.push({ t: "Search", tip: "Supports search (NIP-50)" })
            if (d.supported_nips.indexOf(77) >= 0) b.push({ t: "Sync", tip: "Supports fast sync (NIP-77)" })
            if (d.min_pow > 0) b.push({ t: "PoW " + d.min_pow, tip: "Needs " + d.min_pow + " bits of proof of work" })
            return b
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                visible: rr.statusColor.length > 0
                width: 9; height: 9; radius: 4.5; color: rr.statusColor || "transparent"
            }
            Rectangle {
                width: 26; height: 26; radius: Skin.pill > 0 ? 13 : 3; color: Skin.inset; clip: true
                Text { anchors.centerIn: parent; textFormat: Text.PlainText; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                    text: ((rr.d && rr.d.name) || settings.hostOf(rr.url)).charAt(0).toUpperCase() }
                // The icon is the operator's choice of host: loaded when it's
                // on the relay's own host, or if you load strangers' pictures.
                Image {
                    anchors.fill: parent; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 52
                    source: rr.d && rr.d.icon && (MediaPrefs.strangerMedia || settings.hostOf(rr.d.icon) === settings.hostOf(rr.url)) ? rr.d.icon : ""
                }
            }
            MouseArea {
                Layout.fillWidth: true
                implicitHeight: nameCol.implicitHeight
                cursorShape: rr.d ? Qt.PointingHandCursor : Qt.ArrowCursor
                enabled: rr.d !== null
                onClicked: rr.open = !rr.open
                Accessible.role: Accessible.Button
                Accessible.name: (rr.open ? "Hide" : "Show") + " details for " + rr.url
                ColumnLayout {
                    id: nameCol
                    anchors.left: parent.left; anchors.right: parent.right
                    spacing: 2
                    RowLayout {
                        spacing: 6
                        Layout.fillWidth: true
                        Text { textFormat: Text.PlainText; visible: text.length > 0; text: rr.d && rr.d.name ? rr.d.name : ""; elide: Text.ElideRight
                            Layout.maximumWidth: 220; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold }
                        Repeater {
                            model: rr.badges
                            Rectangle {
                                required property var modelData
                                implicitWidth: bt.implicitWidth + 12; implicitHeight: 18; radius: Skin.pill > 0 ? 9 : 2
                                color: "transparent"; border.width: 1; border.color: modelData.warn ? Skin.warn : Skin.line
                                Text { id: bt; anchors.centerIn: parent; textFormat: Text.PlainText; text: parent.modelData.t
                                    color: parent.modelData.warn ? Skin.warn : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 11 }
                                HoverHandler { id: bh }
                                ToolTip.visible: bh.hovered; ToolTip.delay: 300; ToolTip.text: modelData.tip
                            }
                        }
                        Item { Layout.fillWidth: true }
                    }
                    Text { Layout.fillWidth: true; text: rr.url; elide: Text.ElideRight; textFormat: Text.PlainText
                        color: rr.d && rr.d.name ? Skin.textMuted : Skin.text; font.family: Skin.monoFont; font.pixelSize: 12 }
                }
            }
            Text { visible: rr.note.length > 0; textFormat: Text.PlainText; text: rr.note; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            Quiet { visible: rr.pending; Layout.fillWidth: false; text: rr.pendingText }
            SmallButton { visible: rr.removable && !rr.pending; enabled: Session.relayPending.length === 0; text: "Remove"
                onClicked: rr.remove(); Accessible.name: rr.removeLabel }
        }
        // Details (plain text: it's the relay operator's).
        ColumnLayout {
            visible: rr.open && rr.d !== null
            Layout.fillWidth: true
            Layout.leftMargin: 36
            Layout.bottomMargin: 6
            spacing: 4
            Quiet { visible: text.length > 0; text: rr.d ? rr.d.description : ""; color: Skin.text }
            Quiet { visible: rr.d && rr.d.error.length > 0; text: rr.d ? "Couldn't read its information: " + rr.d.error + "." : "" }
            Quiet { visible: text.length > 0
                text: rr.d && rr.d.software ? "Software: " + rr.d.software.replace(/^git\+/, "").replace(/\.git$/, "") + (rr.d.version ? " " + rr.d.version : "") : "" }
            Quiet { visible: rr.d && rr.d.supported_nips.length > 0; text: rr.d ? "Supports NIPs " + rr.d.supported_nips.join(", ") : "" }
            Quiet {
                readonly property var lim: rr.d ? [
                    rr.d.max_message_length ? "messages up to " + Math.round(rr.d.max_message_length / 1024) + " KB" : "",
                    rr.d.max_subscriptions ? rr.d.max_subscriptions + " subscriptions at once" : ""].filter(x => x.length > 0) : []
                visible: lim.length > 0; text: "Limits: " + lim.join(", ")
            }
            Quiet { visible: text.length > 0; text: rr.d && rr.d.contact ? "Contact: " + rr.d.contact : "" }
            RowLayout {
                spacing: 8
                SmallButton { visible: rr.d && rr.d.pubkey.length > 0; text: "Operator's profile"
                    onClicked: { settings.close(); settings.win.openLink("profile:" + rr.d.pubkey) } }
                SmallButton { visible: rr.d && rr.d.payments_url.length > 0; text: "Membership"; onClicked: Qt.openUrlExternally(rr.d.payments_url) }
                SmallButton { visible: rr.d && rr.d.posting_policy.length > 0; text: "Posting policy"; onClicked: Qt.openUrlExternally(rr.d.posting_policy) }
            }
            Quiet { visible: rr.d && rr.d.fetched_at > 0
                text: rr.d ? "Checked " + new Date(rr.d.fetched_at * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) : "" }
        }
    }

    contentItem: ColumnLayout {
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 20
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: "Settings"
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.titleSize
                font.weight: Skin.titleWeight
                Accessible.role: Accessible.Heading
            }
            IconButton { iconPath: Icons.close; label: "Close settings"; onClicked: settings.close() }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        RowLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0

        // Sections.
        ListView {
            id: tabList
            Layout.preferredWidth: 180
            Layout.fillHeight: true
            Layout.topMargin: 12
            model: settings.tabs
            currentIndex: settings.tabs.findIndex(t => t.key === settings.tab)
            keyNavigationEnabled: true
            activeFocusOnTab: true
            Keys.onUpPressed: settings.tab = settings.tabs[Math.max(0, currentIndex - 1)].key
            Keys.onDownPressed: settings.tab = settings.tabs[Math.min(settings.tabs.length - 1, currentIndex + 1)].key
            Accessible.role: Accessible.PageTabList
            delegate: Rectangle {
                id: tabItem
                required property var modelData
                required property int index
                readonly property bool active: settings.tab === modelData.key
                width: tabList.width - 16
                x: 8
                height: 38
                radius: Skin.pill > 0 ? 19 : Math.max(2, Skin.radius / 4)
                color: active ? Skin.surfaceRaised : (tabHover.hovered ? Qt.rgba(1, 1, 1, 0.04) : "transparent")
                Rectangle { visible: tabItem.active && Skin.pill === 0; width: 2; height: parent.height - 12; anchors.verticalCenter: parent.verticalCenter; color: Skin.accent }
                Text {
                    textFormat: Text.PlainText
                    anchors.verticalCenter: parent.verticalCenter
                    x: 14
                    text: tabItem.modelData.label
                    color: tabItem.active ? Skin.text : Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 14
                    font.weight: tabItem.active ? Font.DemiBold : Font.Normal
                }
                HoverHandler { id: tabHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: settings.tab = tabItem.modelData.key }
                Accessible.role: Accessible.PageTab
                Accessible.name: modelData.label
            }
        }
        Rectangle { Layout.fillHeight: true; Layout.preferredWidth: 1; color: Skin.line }

        ScrollView {
            id: scroller
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            ColumnLayout {
                id: page
                readonly property var wallet: JSON.parse(Actions.walletJson || "{}")
                width: scroller.availableWidth - 40
                x: 20
                spacing: 12

                Item { Layout.preferredHeight: 4 }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "appearance"
                    // ---- Appearance
                    SectionTitle { text: "Appearance" }
                    RowLayout {
                        spacing: 8
                        Repeater {
                            model: Skin.available
                            SmallButton {
                                required property string modelData
                                text: modelData.charAt(0).toUpperCase() + modelData.slice(1)
                                checkable: true
                                checked: Skin.active === modelData
                                onClicked: Skin.use(modelData)
                                background: Rectangle { implicitHeight: 34; implicitWidth: 100; radius: Skin.pill > 0 ? 17 : 0
                                    color: parent.checked ? Skin.accent : "transparent"
                                    border.width: parent.visualFocus ? 2 : 1; border.color: parent.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: parent.text; color: parent.checked ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet {
                        text: Skin.omarchyAvailable
                              ? "Omarchy follows your desktop theme (now: " + OmarchyTheme.themeName + ") and changes when you switch themes."
                              : "The Omarchy skin appears when Nevermore runs on Omarchy."
                    }

                    Text { textFormat: Text.PlainText; text: "Interface size"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                    Quiet { text: "Makes text, icons and spacing larger or smaller together. Each computer keeps its own size. Applies after Nevermore restarts." }
                    Flow {
                        id: sizes
                        Layout.fillWidth: true
                        spacing: 8
                        enabled: !Actions.uiScaleFromEnv()
                        readonly property real atLaunch: Actions.uiScaleAtLaunch()
                        Repeater {
                            model: [0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0]
                            SmallButton {
                                required property real modelData
                                readonly property bool chosen: Math.abs(Skin.prefs.uiScale - modelData) < 0.001
                                text: Math.round(modelData * 100) + "%"
                                checkable: true
                                checked: chosen
                                Accessible.name: "Interface size " + text
                                onClicked: {
                                    checked = Qt.binding(() => chosen)
                                    if (chosen) return
                                    Skin.prefs.uiScale = modelData
                                    Skin.prefs.sync()
                                    if (Math.abs(modelData - sizes.atLaunch) < 0.001) return
                                    restartConfirm.ask("Restart Nevermore?",
                                        "The new interface size (" + text + ") applies when Nevermore restarts. Your columns and drafts stay as they are.",
                                        "Restart now", "", () => { if (Actions.restart()) Qt.quit() })
                                }
                                background: Rectangle { implicitHeight: 34; implicitWidth: 64; radius: Skin.pill > 0 ? 17 : 0
                                    color: parent.checked ? Skin.accent : "transparent"
                                    border.width: parent.visualFocus ? 2 : 1; border.color: parent.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: parent.text; color: parent.checked ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet {
                        visible: !sizes.enabled
                        text: "QT_SCALE_FACTOR is set to " + sizes.atLaunch + " outside Nevermore, which takes the place of this setting."
                    }
                    Quiet {
                        visible: sizes.enabled && Math.abs(Skin.prefs.uiScale - sizes.atLaunch) > 0.001
                        text: "Now " + Math.round(sizes.atLaunch * 100) + "%. " + Math.round(Skin.prefs.uiScale * 100) + "% applies when Nevermore restarts."
                        color: Skin.accent
                    }
                    ConfirmDialog { id: restartConfirm; danger: false; cancelText: "Later" }

                    Text { textFormat: Text.PlainText; text: "Accent colour"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                    Quiet { text: Skin.active === "omarchy" ? "For the Omarchy skin; Default follows your desktop theme's accent." : "For the " + Skin.active.charAt(0).toUpperCase() + Skin.active.slice(1) + " skin. Each skin keeps its own." }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            // Default first, then a small, considered set.
                            model: [
                                { name: "Default", color: "" }, { name: "Ember", color: "#e0566b" }, { name: "Amber", color: "#e8a33d" },
                                { name: "Moss", color: "#6fbf73" }, { name: "Tide", color: "#3fb8c4" }, { name: "Cobalt", color: "#5b7cff" },
                                { name: "Orchid", color: "#d36ee6" }, { name: "Bone", color: "#d9cfbf" }
                            ]
                            Button {
                                id: swatch
                                required property var modelData
                                readonly property bool chosen: Skin.accentOverride === modelData.color
                                implicitHeight: 34
                                leftPadding: 10; rightPadding: 12
                                onClicked: Skin.setAccent(modelData.color)
                                Accessible.name: "Accent: " + modelData.name
                                Accessible.checkable: true
                                Accessible.checked: chosen
                                contentItem: Row {
                                    spacing: 8
                                    Rectangle {
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: 14; height: 14; radius: 7
                                        // Default shows the skin's own accent.
                                        color: swatch.modelData.color.length > 0 ? swatch.modelData.color
                                            : (Skin.active === "neon" ? Skin.neon.accent : Skin.active === "omarchy" ? Skin.omarchy.accent : Skin.gothic.accent)
                                    }
                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        textFormat: Text.PlainText; text: swatch.modelData.name; color: Skin.text
                                        font.family: Skin.bodyFont; font.pixelSize: 13
                                    }
                                }
                                background: Rectangle { radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                                    border.width: swatch.chosen || swatch.visualFocus ? 2 : 1
                                    border.color: swatch.visualFocus ? Skin.link : (swatch.chosen ? Skin.accent : Skin.line) }
                            }
                        }
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "posting"
                    // ---- Posting
                    SectionTitle { text: "Posting" }
                    RowLayout {
                        spacing: 8
                        CheckBox {
                            id: clientTagBox
                            checked: Actions.clientTag
                            onToggled: Actions.setClientTag(checked)
                            Accessible.name: clientTagLabel.text
                        }
                        Text {
                            textFormat: Text.PlainText
                            id: clientTagLabel
                            text: "Use Nevermore client ID tag"
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: Skin.bodySize
                            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { clientTagBox.toggle(); Actions.setClientTag(clientTagBox.checked) } }
                        }
                    }
                    Quiet { text: "Adds [\"client\", \"Nevermore\"] to public posts so others can see which app posted them. Never added to private messages." }
                    Toggle {
                        text: "Search relays for people to mention"
                        checked: Actions.mentionRelaySearch
                        onToggled: Actions.setMentionRelaySearch(checked)
                    }
                    Quiet { text: "Typing @name suggests people from what's already on this computer, people you follow first. When nothing here matches, this also asks your search relays, which sends them what you typed." }
                    RowLayout {
                        spacing: 10
                        Toggle {
                            id: powToggle
                            text: "Proof of work on my notes"
                            checked: Actions.powBits > 0
                            onToggled: Actions.setPowBits(checked ? 16 : 0)
                        }
                        Stepper {
                            visible: Actions.powBits > 0
                            from: 1; to: 32
                            value: Math.max(1, Actions.powBits)
                            onValueModified: Actions.setPowBits(value)
                            implicitHeight: 26
                            font.pixelSize: 12
                            Accessible.name: "Proof of work bits"
                        }
                        Text {
                            textFormat: Text.PlainText; visible: Actions.powBits > 0; text: "bits · " + (Actions.hashRate >= 0 ? Actions.powEstimate(Actions.powBits) : "")
                            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    }
                    RowLayout {
                        spacing: 8
                        Text { textFormat: Text.PlainText; text: "Show ⛏ on notes with at least"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                        Stepper {
                            from: 1; to: 64
                            value: Math.max(1, Actions.powBadgeMin)
                            onValueModified: Actions.setPowBadgeMin(value)
                            implicitHeight: 26
                            font.pixelSize: 12
                            Accessible.name: "Proof of work badge threshold, bits"
                        }
                        Text { textFormat: Text.PlainText; text: "bits"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    }

                    // ---- Reactions
                    SectionTitle { text: "Reactions" }
                    RowLayout {
                        id: reactionRow
                        spacing: 8
                        readonly property var saved: { try { return JSON.parse(Actions.reactionsJson) } catch (e) { return [] } }
                        // Which square the picker fills.
                        property int editing: -1
                        // Saved as a list: empty squares drop out, the first is the default.
                        function store(list) { Actions.setReactions(JSON.stringify(list.filter(t => t && t.length > 0))) }
                        function put(i, text) {
                            const list = saved.slice()
                            const dup = list.indexOf(text)
                            if (dup >= 0 && dup !== i) list[dup] = list[i] || ""   // already there: swap
                            if (i < list.length) list[i] = text; else list.push(text)
                            store(list)
                        }
                        function clear(i) { const list = saved.slice(); list.splice(i, 1); store(list) }
                        function makeDefault(i) { const list = saved.slice(); const t = list.splice(i, 1)[0]; store([t].concat(list)) }

                        Repeater {
                            model: 6
                            ColumnLayout {
                                id: slot
                                required property int index
                                readonly property string emoji: reactionRow.saved[index] || ""
                                readonly property bool isDefault: index === 0 && emoji.length > 0
                                spacing: 4
                                AbstractButton {
                                    id: square
                                    Layout.preferredWidth: 46
                                    Layout.preferredHeight: 40
                                    hoverEnabled: true
                                    // An empty square past the first empty one waits its turn.
                                    enabled: slot.index <= reactionRow.saved.length
                                    opacity: enabled ? 1 : 0.4
                                    onClicked: { reactionRow.editing = slot.index; reactionPicker.parent = square; reactionPicker.anchorItem = square; reactionPicker.open() }
                                    Accessible.name: (slot.emoji.length > 0 ? "Reaction " + (slot.index + 1) + ": " + (slot.emoji === "+" ? "like" : slot.emoji) : "Add a reaction")
                                        + (slot.isDefault ? ", the default" : "") + ". Choose an emoji"
                                    ToolTip.visible: hovered
                                    ToolTip.delay: 600
                                    ToolTip.text: slot.emoji.length > 0 ? "Choose another emoji" : "Add a reaction"
                                    background: Rectangle {
                                        color: square.hovered ? Skin.surfaceRaised : Skin.inset
                                        radius: Skin.radius / 3
                                        border.width: slot.isDefault || square.visualFocus || (reactionPicker.opened && reactionRow.editing === slot.index) ? 2 : 1
                                        border.color: square.visualFocus || (reactionPicker.opened && reactionRow.editing === slot.index) ? Skin.link
                                            : (slot.isDefault ? Skin.accent : Skin.line)
                                    }
                                    contentItem: Text {
                                        textFormat: Text.PlainText
                                        text: slot.emoji.length > 0 ? slot.emoji : "·"
                                        color: slot.emoji.length > 0 ? Skin.text : Skin.textMuted
                                        font.pixelSize: 20
                                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                                    }
                                    // Remove (not the last one left).
                                    AbstractButton {
                                        id: removeBtn
                                        visible: slot.emoji.length > 0 && reactionRow.saved.length > 1 && (square.hovered || hovered || visualFocus)
                                        anchors.top: parent.top; anchors.right: parent.right
                                        anchors.topMargin: -6; anchors.rightMargin: -6
                                        width: 18; height: 18
                                        hoverEnabled: true
                                        onClicked: reactionRow.clear(slot.index)
                                        Accessible.name: "Remove reaction " + (slot.index + 1)
                                        background: Rectangle { radius: 9; color: removeBtn.hovered ? Skin.danger : Skin.surfaceRaised; border.width: 1; border.color: Skin.lineActive }
                                        contentItem: Text { textFormat: Text.PlainText; text: "×"; color: removeBtn.hovered ? "white" : Skin.text; font.pixelSize: 12
                                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                    }
                                }
                                // The default, or a star to make this one the default.
                                AbstractButton {
                                    id: star
                                    Layout.alignment: Qt.AlignHCenter
                                    implicitWidth: 46; implicitHeight: 18
                                    visible: slot.emoji.length > 0
                                    enabled: !slot.isDefault
                                    hoverEnabled: true
                                    onClicked: reactionRow.makeDefault(slot.index)
                                    Accessible.name: slot.isDefault ? "Default reaction" : "Make reaction " + (slot.index + 1) + " the default"
                                    ToolTip.visible: hovered && !slot.isDefault
                                    ToolTip.delay: 400
                                    ToolTip.text: "Make this the default"
                                    background: Rectangle { radius: 4; color: "transparent"; border.width: star.visualFocus ? 2 : 0; border.color: Skin.link }
                                    contentItem: Text {
                                        textFormat: Text.PlainText
                                        text: slot.isDefault ? "default" : "★"
                                        color: slot.isDefault ? Skin.accent : (star.hovered ? Skin.accent : Skin.textMuted)
                                        opacity: slot.isDefault || star.hovered || star.visualFocus ? 1 : 0.5
                                        font.family: Skin.bodyFont
                                        font.pixelSize: slot.isDefault ? 11 : 13
                                        font.weight: slot.isDefault ? Font.DemiBold : Font.Normal
                                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                                    }
                                }
                            }
                        }
                        SmallButton { Layout.alignment: Qt.AlignTop; text: "Reset"; onClicked: Actions.setReactions("[]") }
                        EmojiPicker {
                            id: reactionPicker
                            standardOnly: true
                            onPicked: (text, code, url) => { if (reactionRow.editing >= 0) reactionRow.put(reactionRow.editing, text) }
                        }
                    }
                    Quiet { text: "Six reactions to choose from: hold or right-click the reaction button on a note. Click a square to pick its emoji; the default (outlined) is what a click or f sends. Click ★ under another to make it the default." }

                }
                ColumnLayout {
                    id: assistantTab
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "assistant"
                    readonly property var backends: [
                        { key: "", label: "Whichever is installed" }, { key: "claude", label: "Claude Code" },
                        { key: "opencode", label: "OpenCode" }, { key: "off", label: "Off" }
                    ]
                    function save(backend) { Actions.setAssistantPrefs(backend === undefined ? Actions.aiBackend : backend, aiModel.text, localUrl.text, localModel.text) }
                    component PrefField: TextField {
                        id: pf
                        Layout.fillWidth: true
                        Layout.preferredHeight: 34
                        placeholderTextColor: Skin.textMuted
                        color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12
                        background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                            border.width: pf.activeFocus ? 2 : 1; border.color: pf.activeFocus ? Skin.link : Skin.line }
                        onEditingFinished: assistantTab.save()
                    }
                    SectionTitle { text: "Lenore" }
                    Quiet { text: "Lenore is your assistant: Lenore builds columns, decks and dashboards, and finds people and posts. Lenore only reads; anything that would be signed waits for your approval. Choose the program Lenore runs on." }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: assistantTab.backends
                            SmallButton {
                                required property var modelData
                                text: (Actions.aiBackend === modelData.key ? "● " : "") + modelData.label
                                onClicked: assistantTab.save(modelData.key)
                                Accessible.name: "Run Lenore on " + modelData.label
                            }
                        }
                    }
                    PrefField { id: aiModel; text: Actions.aiModel; placeholderText: "Model (blank = the program's default)"; Accessible.name: "Lenore's model" }

                    SectionTitle { text: "Local model for column rules" }
                    Quiet { text: "A column can have a rule in plain words, like “no memes”. A model running on this computer or your own network reads each post and keeps the ones that fit. Any OpenAI-compatible server works: Ollama, llama.cpp, LM Studio. Posts never go to an outside service." }
                    PrefField { id: localUrl; text: Actions.classifierUrl; placeholderText: "http://127.0.0.1:11434/v1"; Accessible.name: "Local model address" }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        PrefField { id: localModel; text: Actions.classifierModel; placeholderText: "Model name (for Ollama, e.g. llama3.2); blank = rules off"; Accessible.name: "Local model name" }
                        SmallButton { text: "Test"; enabled: Actions.classifierModel.length > 0; onClicked: Actions.testClassifier() }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "account"
                    // ---- Sync
                    SectionTitle { text: "Sync" }
                    Toggle {
                        text: "Sync decks and settings between my devices"
                        checked: Actions.syncSettings
                        onToggled: Actions.setSyncSettings(checked)
                    }
                    Quiet { text: "Saved on your own relays, encrypted so only you can read them (your signer encrypts and decrypts). Each change asks your signer once, a few seconds after you stop changing things." }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "appearance"
                    // ---- Profiles
                    SectionTitle { text: "Profiles" }
                    Quiet { text: "Tabs on profiles, in this order. Optional tabs only appear when the person has that kind of content. About always shows: it has trust and safety information." }
                    Repeater {
                        id: tabPrefs
                        readonly property var tabs: Actions.profileTabsJson.length > 0 ? JSON.parse(Actions.profileTabsJson) : []
                        function save(list) { Actions.setProfileTabs(JSON.stringify(list.map(t => t.key)), JSON.stringify(list.filter(t => t.hidden).map(t => t.key))) }
                        function move(i, d) { const l = tabs.slice(); const j = i + d; if (j < 0 || j >= l.length) return; const t = l[i]; l[i] = l[j]; l[j] = t; save(l) }
                        model: tabs
                        RowLayout {
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            spacing: 8
                            Toggle {
                                Layout.fillWidth: true
                                text: modelData.label + (modelData.optional ? "  (when they have it)" : "")
                                checked: !modelData.hidden
                                enabled: modelData.key !== "about"
                                onToggled: { const l = tabPrefs.tabs.slice(); l[index] = Object.assign({}, l[index], { hidden: !checked }); tabPrefs.save(l) }
                            }
                            IconButton { iconPath: "M18 15l-6-6-6 6"; label: "Move " + modelData.label + " up"; enabled: index > 0; onClicked: tabPrefs.move(index, -1) }
                            IconButton { iconPath: "M6 9l6 6 6-6"; label: "Move " + modelData.label + " down"; enabled: index < tabPrefs.tabs.length - 1; onClicked: tabPrefs.move(index, 1) }
                        }
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "safety"
                    // ---- Spam
                    SectionTitle { text: "Spam" }
                    RowLayout {
                        spacing: 10
                        Toggle {
                            text: "Collapse likely spam replies from strangers"
                            checked: Actions.spamFilter
                            onToggled: Actions.setSpamFilter(checked, Actions.spamThreshold)
                        }
                        Text { textFormat: Text.PlainText; visible: Actions.spamFilter; text: "at"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                        Stepper {
                            visible: Actions.spamFilter
                            from: 50; to: 99
                            value: Actions.spamThreshold > 0 ? Actions.spamThreshold : 90
                            onValueModified: Actions.setSpamFilter(true, value)
                            implicitHeight: 26
                            font.pixelSize: 12
                            Accessible.name: "Spam score threshold, percent"
                        }
                        Text { textFormat: Text.PlainText; visible: Actions.spamFilter; text: "% spam score"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    }
                    Quiet { text: "Uses the nspam model on this computer to score an author from their recent notes. Never applies to people you follow; \"Not spam\" on a note exempts its author. Higher means fewer notes collapsed." }
                    Toggle {
                        text: "Let strangers' replies through with " + Math.max(1, Actions.powBadgeMin) + "+ bits of proof of work"
                        checked: Actions.powPassesTrust
                        onToggled: Actions.setPowPassesTrust(checked)
                    }
                    Quiet { text: "Replies from outside your network are normally collapsed. Proof of work costs the sender computing time, so enough of it can stand in for trust. They're still checked for spam. The number of bits is your ⛏ badge setting (Posting & alerts)." }

                    Text { textFormat: Text.PlainText; text: "TrustR"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 10 }
                    Quiet { text: "Ranks people from your point of view, far past the people your follows know. Nevermore uses it for strangers; your own network still decides first. The request you sign and the ranking TrustR makes are both public." }
                    Quiet {
                        visible: settings.trustr.on === true
                        text: Number(settings.trustr.people || 0).toLocaleString(Qt.locale(), "f", 0) + " people ranked on "
                            + new Date((settings.trustr.at || 0) * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
                            + (settings.trustr.stale ? (settings.trustr.auto ? ". Automatic refreshes haven't worked lately." : ". That's over a week ago: refresh it to count what changed since.") : ".")
                    }
                    Quiet { visible: settings.trustr.working === true; text: (settings.trustr.step || "Working") + "…  This can take several minutes; you can close Settings." }
                    Text {
                        Layout.fillWidth: true
                        visible: (settings.trustr.error || "").length > 0
                        text: settings.trustr.error || ""
                        textFormat: Text.PlainText; wrapMode: Text.Wrap; color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12
                    }
                    RowLayout {
                        spacing: 10
                        SmallButton { text: settings.trustr.on ? "Refresh now" : "Use TrustR"; enabled: settings.trustr.working !== true; onClicked: Actions.askTrustr() }
                        SmallButton { visible: settings.trustr.waiting === true; text: "Check again"; onClicked: Actions.checkTrustr() }
                        SmallButton { visible: settings.trustr.working === true || settings.trustr.waiting === true; text: "Cancel"; onClicked: Actions.cancelTrustr() }
                        SmallButton { visible: settings.trustr.on === true; text: "Turn off"; onClicked: Actions.stopTrustr() }
                    }
                    Toggle {
                        visible: settings.trustr.on === true || settings.trustr.auto === true
                        text: "Refresh automatically"
                        checked: settings.trustr.auto === true
                        onToggled: Actions.setTrustrAuto(checked ? 7 : 0)
                    }
                    RowLayout {
                        visible: settings.trustr.auto === true
                        spacing: 8
                        Repeater {
                            model: [ { label: "Every week", days: 7 }, { label: "Every 2 weeks", days: 14 }, { label: "Every month", days: 30 } ]
                            SmallButton {
                                id: every
                                required property var modelData
                                text: modelData.label
                                // Not checkable: a click on the one in use would clear it.
                                readonly property bool on: settings.trustr.every_days === modelData.days
                                Accessible.role: Accessible.RadioButton
                                Accessible.checkable: true
                                Accessible.checked: on
                                onClicked: Actions.setTrustrAuto(modelData.days)
                                background: Rectangle { implicitHeight: 34; implicitWidth: 120; radius: Skin.pill > 0 ? 17 : 0
                                    color: every.on ? Skin.accent : "transparent"
                                    border.width: every.visualFocus ? 2 : 1; border.color: every.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: every.text; color: every.on ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet {
                        visible: settings.trustr.on === true || settings.trustr.auto === true
                        text: "While Nevermore is open, or the next time you open it, it sends a new public request to your signer without asking here first. Your signer still decides: let it always allow kind 37572 from Nevermore and refreshes are silent. For this account on this device."
                            + (settings.trustr.auto ? " Next: " + (settings.trustr.next * 1000 <= Date.now() ? "due now."
                                : new Date(settings.trustr.next * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat) + ".") : "")
                    }

                    Text { textFormat: Text.PlainText; text: "Other trust providers"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 10 }
                    Quiet { text: "Any service that publishes NIP-85 rank cards. Nevermore uses them for strangers TrustR hasn't ranked. Saved in your public provider list (kind 10040), which other apps read too." }
                    Quiet { visible: (settings.safety.providers || []).length === 0; text: "None." }
                    Repeater {
                        model: settings.safety.providers || []
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            Text { Layout.fillWidth: true; text: modelData.name + (modelData.reason ? "  ·  " + modelData.reason : "")
                                textFormat: Text.PlainText; elide: Text.ElideRight; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13 }
                            SmallButton { text: "Remove"
                                onClicked: Actions.setTrustProvider(modelData.pubkey, "", false) }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: providerKey
                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            placeholderText: "Service key (npub)"
                            placeholderTextColor: Skin.textMuted
                            color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: providerKey.activeFocus ? 2 : 1; border.color: providerKey.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Trust provider service key"
                        }
                        TextField {
                            id: providerRelay
                            Layout.preferredWidth: 220
                            Layout.preferredHeight: 34
                            placeholderText: "wss://relay"
                            placeholderTextColor: Skin.textMuted
                            color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: providerRelay.activeFocus ? 2 : 1; border.color: providerRelay.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Trust provider relay"
                        }
                        SmallButton { text: "Add"; enabled: providerKey.text.length > 0
                            onClicked: { Actions.setTrustProvider(providerKey.text, providerRelay.text, true); providerKey.text = ""; providerRelay.text = "" } }
                    }
                    // Providers people you follow use: copy one (their view of trust).
                    RowLayout {
                        spacing: 10
                        SmallButton { text: "See what people you follow use"; onClicked: Actions.loadFriendProviders() }
                    }
                    Repeater {
                        model: Actions.friendProvidersJson.length > 0 ? JSON.parse(Actions.friendProvidersJson) : []
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Text { Layout.fillWidth: true; text: modelData.service.slice(0, 16) + "…" + (modelData.relay.length > 0 ? "  " + modelData.relay : "")
                                    textFormat: Text.PlainText; elide: Text.ElideRight; color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12 }
                                Text { Layout.fillWidth: true
                                    text: "Used by " + modelData.users.join(", ") + (modelData.count > modelData.users.length ? " and " + (modelData.count - modelData.users.length) + " more" : "")
                                    textFormat: Text.PlainText; elide: Text.ElideRight; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                            }
                            SmallButton { text: "Use"; onClicked: Actions.setTrustProvider(modelData.service, modelData.relay, true) }
                        }
                    }
                    Quiet {
                        visible: Actions.friendProvidersJson === "[]"
                        text: "Nobody you follow has a trust provider list yet."
                    }

                    Text { textFormat: Text.PlainText; text: "Not spam"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 10 }
                    Quiet { text: "People you marked \"Not spam\". Filters never collapse their posts. Kept with your settings." }
                    Quiet { visible: (settings.safety.safelist || []).length === 0; text: "Nobody yet." }
                    Repeater {
                        model: settings.safety.safelist || []
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            Text { Layout.fillWidth: true; text: modelData.name; textFormat: Text.PlainText; elide: Text.ElideRight
                                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { settings.close(); settings.openProfile(modelData.pubkey) } }
                                HoverHandler { cursorShape: Qt.PointingHandCursor } }
                            SmallButton { text: "Remove"; onClicked: Actions.unsafelist(modelData.pubkey) }
                        }
                    }

                    Text { textFormat: Text.PlainText; text: "Filtered this session"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 10 }
                    Quiet { text: "Authors whose posts were collapsed since Nevermore started, and why. Nothing is deleted: collapsed posts open with a click." }
                    Quiet { visible: (settings.safety.filtered || []).length === 0; text: "Nothing filtered yet." }
                    Repeater {
                        model: settings.safety.filtered || []
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Text { Layout.fillWidth: true; text: modelData.name; textFormat: Text.PlainText; elide: Text.ElideRight
                                    color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { settings.close(); settings.openProfile(modelData.pubkey) } }
                                    HoverHandler { cursorShape: Qt.PointingHandCursor } }
                                Text { Layout.fillWidth: true; text: modelData.reason + " · " + modelData.count + (modelData.count === 1 ? " post" : " posts")
                                    textFormat: Text.PlainText; elide: Text.ElideRight; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                            }
                            SmallButton { text: "Not spam"; onClicked: Actions.notSpam(modelData.pubkey) }
                        }
                    }
                    Quiet {
                        visible: (settings.safety.noisy_relays || []).length > 0
                        text: "Relays dropped for this session because most of what they sent was the same posts again and again. Your own relays are never dropped."
                    }
                    Repeater {
                        model: settings.safety.noisy_relays || []
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Text { Layout.fillWidth: true; text: modelData.name; textFormat: Text.PlainText; elide: Text.ElideRight
                                    color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12 }
                                Text { Layout.fillWidth: true; text: modelData.count + " duplicate posts"
                                    textFormat: Text.PlainText; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                            }
                            SmallButton { text: "Use again"; onClicked: Actions.forgiveRelay(modelData.name) }
                        }
                    }

                    // ---- Audit log
                    SectionTitle { text: "Signed by Nevermore" }
                    Quiet { text: "Everything Nevermore asked your signer to sign for this account, newest first. Changes to your profile, follows, mutes and relays are described; ones you cancelled or your signer declined are listed too." }
                    Quiet { visible: (settings.safety.signatures || []).length === 0; text: "Nothing signed yet." }
                    Repeater {
                        model: (settings.safety.signatures || []).slice(0, settings.auditShown)
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            Text {
                                Layout.preferredWidth: 92
                                Layout.alignment: Qt.AlignTop
                                text: new Date(modelData.at * 1000).toLocaleString(Qt.locale(), "d MMM HH:mm")
                                textFormat: Text.PlainText; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                            }
                            Text {
                                Layout.fillWidth: true
                                text: modelData.summary
                                textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight
                                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                            }
                            Text {
                                Layout.alignment: Qt.AlignTop
                                visible: modelData.outcome !== "signed"
                                text: modelData.outcome === "cancelled" ? "Cancelled" : modelData.outcome === "declined" ? "Declined by signer" : "Failed"
                                textFormat: Text.PlainText; color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12
                            }
                        }
                    }
                    SmallButton {
                        visible: (settings.safety.signatures || []).length > settings.auditShown
                        text: "Show more"
                        onClicked: settings.auditShown += 20
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "posting"
                    // ---- Notifications
                    SectionTitle { text: "Notifications" }
                    RowLayout {
                        spacing: 8
                        Repeater {
                            model: [ { label: "From everyone", net: false }, { label: "Only from my network", net: true } ]
                            SmallButton {
                                required property var modelData
                                text: modelData.label
                                checkable: true
                                checked: Actions.networkNotifications === modelData.net
                                onClicked: Actions.setNetworkNotifications(modelData.net)
                                background: Rectangle { implicitHeight: 34; implicitWidth: 170; radius: Skin.pill > 0 ? 17 : 0
                                    color: parent.checked ? Skin.accent : "transparent"
                                    border.width: parent.visualFocus ? 2 : 1; border.color: parent.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: parent.text; color: parent.checked ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet { text: "\"Only from my network\" collapses notifications from people neither you nor the people you follow follow. Spam filters and \"Not spam\" work either way." }

                    // ---- Spell check
                    SectionTitle { text: "Spell check" }
                    readonly property var spell: JSON.parse(Session.spellJson || "{}")
                    Component.onCompleted: Session.loadSpell()
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: [{ key: "", label: "System language" }]
                                .concat((parent.parent.spell.languages || []).map(l => ({ key: l, label: l.replace("_", "-") })))
                                .concat([{ key: "off", label: "Off" }])
                            SmallButton {
                                required property var modelData
                                text: modelData.label
                                checkable: true
                                checked: (parent.parent.spell.setting || "") === modelData.key
                                onClicked: Session.setSpellLanguage(modelData.key)
                                Accessible.name: "Spell check: " + modelData.label
                                background: Rectangle { implicitHeight: 34; implicitWidth: Math.max(90, parent.contentItem.implicitWidth + 28); radius: Skin.pill > 0 ? 17 : 0
                                    color: parent.checked ? Skin.accent : "transparent"
                                    border.width: parent.visualFocus ? 2 : 1; border.color: parent.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: parent.text; color: parent.checked ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet {
                        text: (parent.spell.active ? "Checking in " + parent.spell.active.replace("_", "-") + ". " : "Spell check is off. ")
                            + "Right-click an underlined word for suggestions or to add it to your dictionary"
                            + (parent.spell.words > 0 ? " (" + parent.spell.words + (parent.spell.words === 1 ? " word" : " words") + " so far, synced with your settings)" : "")
                            + ". English (US) is built in; other languages need a Hunspell dictionary installed (on Arch: hunspell-de, hunspell-es_any, …). Everything is checked on this computer."
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "media"
                    // ---- Media
                    SectionTitle { text: "Media" }
                    Repeater {
                        model: [
                            { key: "autoplayGifs", label: "Play GIFs automatically" },
                            { key: "autoplayVideos", label: "Play videos from people I follow automatically" },
                            { key: "videoMuted", label: "Start videos muted (changes when you unmute one)" },
                            { key: "strangerMedia", label: "Load pictures and media from people I don't follow" },
                            { key: "profileThemes", label: "Show people's profile themes (colors, fonts, backgrounds)" }
                        ].concat(Actions.mpvAvailable ? [{ key: "mpvLive", label: "Play live streams with mpv (try this if streams stall or stutter)" }] : [])
                        RowLayout {
                            required property var modelData
                            spacing: 8
                            CheckBox {
                                id: mediaBox
                                checked: MediaPrefs[modelData.key]
                                onToggled: MediaPrefs[modelData.key] = checked
                                Accessible.name: modelData.label
                            }
                            Text {
                                textFormat: Text.PlainText
                                text: modelData.label
                                color: Skin.text
                                font.family: Skin.bodyFont
                                font.pixelSize: Skin.bodySize
                                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { mediaBox.toggle(); MediaPrefs[modelData.key] = mediaBox.checked } }
                            }
                        }
                    }
                    // The same row as the ones above; this one is a synced preference.
                    RowLayout {
                        spacing: 8
                        CheckBox {
                            id: networkBox
                            checked: Actions.mediaFromNetwork
                            onToggled: Actions.setMediaFromNetwork(checked)
                            Accessible.name: networkLabel.text
                        }
                        Text {
                            id: networkLabel
                            textFormat: Text.PlainText
                            text: "Load pictures and media from people in my network"
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: Skin.bodySize
                            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { networkBox.toggle(); Actions.setMediaFromNetwork(networkBox.checked) } }
                        }
                    }
                    Quiet { text: "Loading media from someone's server tells that server your IP address, so by default only people you follow load automatically. Your network adds the people they follow (unless several of them muted or reported the person). \"People I don't follow\" above loads from everyone." }

                    // ---- Picture cache
                    SectionTitle { text: "Picture cache" }
                    RowLayout {
                        spacing: 10
                        Text {
                            textFormat: Text.PlainText
                            text: "Stored on this computer: " + (Actions.mediaCacheSize.length > 0 ? Actions.mediaCacheSize : "…")
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: Skin.bodySize
                        }
                        SmallButton { text: "Clear"; enabled: Actions.mediaCacheSize !== "Empty" && Actions.mediaCacheSize !== "Clearing…"; onClicked: Actions.clearMediaCache() }
                    }
                    Quiet { text: "Profile pictures, custom emoji and post pictures are kept on this computer (up to 512 MB, oldest removed first) so they don't download again each time. They're stored unencrypted in your data folder; clearing removes them." }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "account"
                    // ---- Accounts
                    SectionTitle { text: "Accounts" }
                    Repeater {
                        model: settings.accounts
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 10
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Text { text: (modelData.name || "Unnamed") + (modelData.active ? "  ·  active" : "")
                                    color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize; textFormat: Text.PlainText; }
                                Text {
                                    textFormat: Text.PlainText; Layout.fillWidth: true; text: modelData.npub; elide: Text.ElideMiddle
                                    color: Skin.textMuted; font.family: Skin.monoFont; font.pixelSize: 11 }
                            }
                            SmallButton { visible: !modelData.active; text: "Switch"; onClicked: Session.switchAccount(modelData.pubkey) }
                            SmallButton { visible: modelData.active; text: "Sign out"; danger: true; onClicked: { Session.signOut(); settings.close() } }
                        }
                    }
                    SmallButton { text: "Add another account"; onClicked: { settings.close(); settings.addAccountRequested() } }
                    Quiet { text: "Each account signs through its own signer connection, kept in your system keyring." }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "about"
                    // ---- About
                    RowLayout {
                        spacing: 14
                        RavenMark { size: 56 }
                        ColumnLayout {
                            spacing: 2
                            Text { textFormat: Text.PlainText; text: settings.about.name; color: Skin.text; font.family: Skin.displayFont
                                font.pixelSize: Skin.bodySize + 10; font.weight: Skin.titleWeight }
                            Quiet { text: "An assistant powered Nostr desktop client with columns and web of trust." }
                        }
                    }
                    GridLayout {
                        columns: 2
                        columnSpacing: 18
                        rowSpacing: 6
                        Layout.topMargin: 6
                        Repeater {
                            model: [
                                ["Version", settings.about.version],
                                ["Build", settings.about.build + (settings.about.date ? "  (" + settings.about.date + ")" : "")],
                                ["Platform", settings.about.platform],
                                ["License", settings.about.license],
                                ["Your data", settings.about.data]
                            ]
                            delegate: Item {
                                required property var modelData
                                required property int index
                                Layout.columnSpan: 2
                                Layout.fillWidth: true
                                implicitHeight: aboutRow.implicitHeight
                                RowLayout {
                                    id: aboutRow
                                    anchors.left: parent.left; anchors.right: parent.right
                                    spacing: 18
                                    Text { Layout.preferredWidth: 90; textFormat: Text.PlainText; text: modelData[0]; color: Skin.textMuted
                                        font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1 }
                                    TextEdit { Layout.fillWidth: true; textFormat: TextEdit.PlainText; text: modelData[1]; readOnly: true; selectByMouse: true
                                        wrapMode: TextEdit.WrapAnywhere; color: Skin.text; font.family: index < 2 ? Skin.monoFont : Skin.bodyFont; font.pixelSize: Skin.bodySize - 1 }
                                }
                            }
                        }
                    }
                    RowLayout {
                        spacing: 8
                        Layout.topMargin: 6
                        SmallButton { text: "Source on GitHub"; onClicked: Qt.openUrlExternally(settings.about.repo) }
                        SmallButton { text: "Report a problem"; onClicked: Qt.openUrlExternally(settings.about.repo + "/issues") }
                        SmallButton { text: "Copy version info"
                            onClicked: { settings.win.copyText(settings.about.name + " " + settings.about.version + " (build " + settings.about.build
                                + ", " + settings.about.date + ") on " + settings.about.platform); Actions.notify("Version info copied") } }
                    }
                    Quiet { Layout.topMargin: 10; text: "Built with Rust, Qt and rust-nostr. Icons from Lucide (ISC). Version info contains nothing about your account, so it's safe to paste into a bug report." }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "compromised"
                    // ---- Compromised key
                    SectionTitle { text: "My key was compromised" }
                    Quiet { text: "If your old key was compromised: sign in with your new key, then work through these steps. People who know you vouch for the new key, and their followers see a warning on your old profile pointing here." }
                    Migration { id: migration; Component.onCompleted: loadVerifies() }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: oldKeyField
                            Layout.fillWidth: true
                            Layout.preferredHeight: 38
                            placeholderText: "Your old (compromised) npub"
                            placeholderTextColor: Skin.textMuted
                            color: Skin.text
                            font.family: Skin.monoFont
                            font.pixelSize: 13
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: oldKeyField.activeFocus ? 2 : 1; border.color: oldKeyField.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Old npub"
                            onAccepted: migration.load(text)
                        }
                        SmallButton { text: "Look up"; enabled: oldKeyField.text.trim().length > 0 && !migration.busy; onClicked: migration.load(oldKeyField.text) }
                    }
                    Quiet { visible: migration.message.length > 0; text: migration.message; color: Skin.text }

                    // 1. The claim
                    ColumnLayout {
                        id: wiz
                        Layout.fillWidth: true
                        readonly property var acct: migration.accountJson.length > 0 ? JSON.parse(migration.accountJson) : null
                        visible: wiz.acct !== null
                        spacing: 8
                        Text { textFormat: Text.PlainText; text: wiz.acct && wiz.acct.claim ? "1. Claim  ✓ posted" : "1. Say what happened"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold }
                        Quiet { visible: !(wiz.acct && wiz.acct.claim); text: "A normal note from your new key naming " + (wiz.acct && wiz.acct.name ? wiz.acct.name : "your old key") + ". Everyone can read it; it's what friends vouch for." }
                        TextArea {
                            id: claimText
                            visible: !(wiz.acct && wiz.acct.claim)
                            Layout.fillWidth: true
                            Layout.preferredHeight: 84
                            wrapMode: TextEdit.Wrap
                            text: migration.draft.length > 0 ? migration.draft : "My old key was compromised. This is my new key. Anything my old key posts now isn't me. If you know me, please check with me another way before you trust or vouch for this."
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: 13
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: claimText.activeFocus ? 2 : 1; border.color: claimText.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Claim message"
                        }
                        RowLayout {
                            visible: !(wiz.acct && wiz.acct.claim)
                            spacing: 8
                            SmallButton { text: "Post claim"; enabled: !migration.busy; onClicked: migration.postClaim(claimText.text) }
                            SmallButton { text: "✦ Draft it for me"; enabled: !migration.busy; onClicked: migration.draftClaim(claimText.text)
                                ToolTip.visible: hovered; ToolTip.text: "Lenore writes a first draft from what's in the box. You edit and post it." }
                        }

                        // 2. Ask friends
                        Text { textFormat: Text.PlainText; text: "2. Ask people who know you to vouch"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                        Quiet { text: !wiz.acct || wiz.acct.friends.length === 0 ? "Nobody found who follows your old key back." : "People your old key followed who follow it back. They'll see the request in their notifications and can vouch after checking with you." }
                        Flow {
                            id: friendFlow
                            Layout.fillWidth: true
                            spacing: 6
                            property var picked: ({})
                            Repeater {
                                model: wiz.acct ? wiz.acct.friends : []
                                Rectangle {
                                    required property var modelData
                                    readonly property bool asked: wiz.acct.asked.indexOf(modelData.pubkey) >= 0
                                    readonly property bool on: asked || friendFlow.picked[modelData.pubkey] === true
                                    height: 28; radius: 14
                                    width: chipText.implicitWidth + 22
                                    color: on ? Skin.accent : Skin.inset
                                    border.width: 1; border.color: on ? Skin.accent : Skin.line
                                    Text { id: chipText; anchors.centerIn: parent; text: (asked ? "✓ " : "") + modelData.name + (modelData.verifies ? "  · verifies key moves" : ""); textFormat: Text.PlainText
                                        color: parent.on ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12 }
                                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; enabled: !parent.asked; onTapped: { const p = Object.assign({}, friendFlow.picked); p[modelData.pubkey] = !p[modelData.pubkey]; friendFlow.picked = p } }
                                    HoverHandler { cursorShape: parent.asked ? Qt.ArrowCursor : Qt.PointingHandCursor }
                                    Accessible.role: Accessible.CheckBox
                                    Accessible.name: modelData.name
                                    Accessible.checked: on
                                }
                            }
                        }
                        SmallButton {
                            readonly property var keys: Object.keys(friendFlow.picked).filter(k => friendFlow.picked[k])
                            text: keys.length > 0 ? "Ask " + keys.length : "Ask"
                            enabled: !migration.busy && keys.length > 0 && !!(wiz.acct && wiz.acct.claim)
                            onClicked: { migration.askFriends(JSON.stringify(keys)); friendFlow.picked = ({}) }
                        }

                        // 3. Profile and follows
                        Text { textFormat: Text.PlainText; text: "3. Bring over your profile and follows"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.topMargin: 6 }
                        Quiet { text: "Copies only the profile fields your new key doesn't have yet. Follows are added in batches; nobody you already follow is removed." }
                        RowLayout {
                            spacing: 8
                            SmallButton { text: "Copy profile"; enabled: !migration.busy && !!wiz.acct && Object.keys(wiz.acct.profile).length > 0; onClicked: migration.copyProfile() }
                            SmallButton { text: wiz.acct && wiz.acct.to_follow > 0 ? "Follow " + wiz.acct.to_follow + " people" : "Follows up to date"
                                enabled: !migration.busy && !!wiz.acct && wiz.acct.to_follow > 0; onClicked: migration.adoptFollows() }
                        }
                    }

                    // ---- Helping others (kind 11871)
                    SectionTitle { text: "Helping friends who lost their key" }
                    Quiet { text: "When someone you know moves to a new key, they ask people to vouch for it. Saying you check key migrations shows on your profile and marks you in their list of people to ask. Only vouch after checking with them another way: a call, in person, or something only they would know." }
                    Toggle {
                        text: "I check key migrations for people I know"
                        checked: migration.verifies
                        enabled: !migration.busy
                        onToggled: migration.setVerifies(checked)
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "wallet"
                    // ---- Wallet
                    SectionTitle { text: "Wallet" }
                    Quiet {
                        text: page.wallet.connected === true
                              ? "Connected" + (page.wallet.balance !== null && page.wallet.balance !== undefined ? " · balance " + page.wallet.balance + " sats" : "")
                                + " · " + page.wallet.spentToday + " sats spent today"
                              : "Connect a wallet with Nostr Wallet Connect (NIP-47) to zap. The connection string is kept only in your system keyring."
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        visible: page.wallet.connected !== true
                        TextField {
                            id: nwcField
                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            placeholderText: "nostr+walletconnect://…"
                            placeholderTextColor: Skin.textMuted
                            echoMode: TextInput.Password
                            color: Skin.text
                            font.family: Skin.monoFont
                            font.pixelSize: 12
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: nwcField.activeFocus ? 2 : 1; border.color: nwcField.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Wallet connection string"
                            onAccepted: if (text.length > 0) { Actions.connectWallet(text); text = "" }
                        }
                        SmallButton { text: "Connect"; enabled: nwcField.text.length > 0 && !Actions.busy
                            onClicked: { Actions.connectWallet(nwcField.text); nwcField.text = "" } }
                    }
                    SmallButton { visible: page.wallet.connected === true; text: "Disconnect wallet"; onClicked: Actions.disconnectWallet() }
                    GridLayout {
                        columns: 3
                        columnSpacing: 10
                        rowSpacing: 6
                        Repeater {
                            model: [
                                { key: "max", label: "Most per zap" },
                                { key: "daily", label: "Most per day" },
                                { key: "confirmAbove", label: "Ask before zapping more than" }
                            ]
                            Text {
                                textFormat: Text.PlainText; required property var modelData; required property int index; Layout.row: 0; Layout.column: index; text: modelData.label
                                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                        }
                        Stepper { id: zapMax; Layout.row: 1; Layout.column: 0; from: 1; to: 10000000; stepSize: 100; editable: true; implicitHeight: 28
                            value: page.wallet.max || 10000; Accessible.name: "Most sats per zap"
                            onValueModified: Actions.setZapLimits(zapMax.value, zapDaily.value, zapConfirm.value) }
                        Stepper { id: zapDaily; Layout.row: 1; Layout.column: 1; from: 1; to: 10000000; stepSize: 1000; editable: true; implicitHeight: 28
                            value: page.wallet.daily || 50000; Accessible.name: "Most sats per day"
                            onValueModified: Actions.setZapLimits(zapMax.value, zapDaily.value, zapConfirm.value) }
                        Stepper { id: zapConfirm; Layout.row: 1; Layout.column: 2; from: 0; to: 10000000; stepSize: 100; editable: true; implicitHeight: 28
                            value: page.wallet.confirmAbove || 1000; Accessible.name: "Ask before zapping more than this many sats"
                            onValueModified: Actions.setZapLimits(zapMax.value, zapDaily.value, zapConfirm.value) }
                    }
                    Quiet { text: "Zaps over the limits are refused before anything is signed. Zapping an account your network says was compromised always asks first." }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "media"
                    // ---- Media servers
                    SectionTitle { text: "Media servers (Blossom)" }
                    Quiet { text: "Your photos and videos upload to the first server and are copied to the others, so they stay up if one goes down. Published as your kind 10063 list. Location and camera details are removed from photos before upload." }
                    Repeater {
                        model: (JSON.parse(Actions.blossomJson || "{}").servers) || []
                        RowLayout {
                            required property string modelData
                            Layout.fillWidth: true
                            Text { Layout.fillWidth: true; text: modelData; elide: Text.ElideRight; textFormat: Text.PlainText
                                color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12 }
                            SmallButton { text: "Remove"; visible: JSON.parse(Actions.blossomJson || "{}").mine === true
                                onClicked: Actions.editBlossom(modelData, false) }
                        }
                    }
                    Quiet { visible: JSON.parse(Actions.blossomJson || "{}").mine === false
                        text: "You haven't chosen servers yet; these defaults are used. Adding one publishes your own list." }
                    RowLayout {
                        Layout.fillWidth: true
                        TextField {
                            id: blossomField
                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            placeholderText: "https://…"
                            placeholderTextColor: Skin.textMuted
                            color: Skin.text
                            font.family: Skin.monoFont
                            font.pixelSize: 12
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: blossomField.activeFocus ? 2 : 1; border.color: blossomField.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Add media server"
                            onAccepted: if (text.length > 0) { Actions.editBlossom(text, true); text = "" }
                        }
                        SmallButton { text: "Add"; enabled: blossomField.text.length > 0
                            onClicked: { Actions.editBlossom(blossomField.text, true); blossomField.text = "" } }
                    }

                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: settings.tab === "relays"
                    // ---- Relays
                    SectionTitle { text: "Relays" }
                    Quiet { text: "Outbox: where your posts go and others read them. Inbox: where others send replies and mentions. These are published as your NIP-65 list; your signer will ask to approve changes. Broadcast and indexer relays have no Nostr list of their own: they're kept with your settings (and synced to your devices when sync is on)." }
                    Repeater {
                        model: [
                            { list: "outbox", title: "Public outbox (write)" },
                            { list: "inbox", title: "Public inbox (read)" },
                            { list: "dm", title: "DM inbox (kind 10050)" },
                            { list: "search", title: "Search (NIP-50, kind 10007)" },
                            { list: "broadcast", title: "Broadcast (every post also goes here)" },
                            { list: "indexer", title: "Indexers (profile and relay-list lookups)" },
                            { list: "blocked", title: "Blocked (never connected to; kind 10006)" }
                        ]
                        ColumnLayout {
                            id: relaySection
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 4
                            readonly property var urls: (JSON.parse(Session.relayConfigJson || "{}")[modelData.list]) || []
                            // Changes to these publish a list, so your signer is asked.
                            readonly property bool signs: ["broadcast", "indexer"].indexOf(modelData.list) < 0
                            readonly property string error: Session.relayError.startsWith(modelData.list + "|") ? Session.relayError.slice(modelData.list.length + 1) : ""
                            readonly property bool adding: Session.relayPending.startsWith(modelData.list + "|") && urls.indexOf(Session.relayPending.slice(modelData.list.length + 1)) < 0
                            Text {
                                textFormat: Text.PlainText; text: modelData.title; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1
                                font.weight: Font.DemiBold; Layout.topMargin: 6 }
                            Quiet { visible: relaySection.urls.length === 0; text: "None yet." }
                            Repeater {
                                model: relaySection.urls
                                RelayRow {
                                    required property string modelData
                                    url: modelData
                                    pending: Session.relayPending === relaySection.modelData.list + "|" + modelData
                                    pendingText: relaySection.signs ? "Waiting for your signer…" : "Saving…"
                                    removable: true
                                    removeLabel: "Remove " + modelData + " from " + relaySection.modelData.title
                                    onRemove: Session.editRelayList(relaySection.modelData.list, modelData, false)
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                TextField {
                                    id: addField
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 34
                                    placeholderText: "wss://…"
                                    placeholderTextColor: Skin.textMuted
                                    color: Skin.text
                                    font.family: Skin.monoFont
                                    font.pixelSize: 12
                                    background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                        border.width: addField.activeFocus ? 2 : 1; border.color: addField.activeFocus ? Skin.link : Skin.line }
                                    Accessible.name: "Add relay to " + relaySection.modelData.title
                                    onAccepted: if (text.length > 0 && Session.relayPending.length === 0) { Session.editRelayList(relaySection.modelData.list, text, true); text = "" }
                                }
                                SmallButton { text: "Add"; enabled: addField.text.length > 0 && Session.relayPending.length === 0
                                    onClicked: { Session.editRelayList(relaySection.modelData.list, addField.text, true); addField.text = "" } }
                            }
                            Quiet { visible: relaySection.adding; text: relaySection.signs ? "Adding… waiting for your signer" : "Saving…" }
                            Quiet { visible: relaySection.error.length > 0; text: "Couldn't change this list: " + relaySection.error; color: Skin.dangerText }
                        }
                    }
                    Quiet { visible: Session.relayDone.length > 0; text: Session.relayDone }
                    Quiet { visible: Session.message.length > 0; text: Session.message; color: Skin.dangerText }
                    Text {
                        textFormat: Text.PlainText; text: "Connected relays"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1
                        font.weight: Font.DemiBold; Layout.topMargin: 10 }
                    Quiet { text: "Everything Nevermore is connected to right now, including relays it reached to read people you follow (outbox)." }
                    RowLayout {
                        Quiet { text: "Click a relay to see what it says about itself (NIP-11). Checked once a day." }
                        SmallButton { text: "Check again"; onClicked: Session.loadRelayDetails(true) }
                    }
                    Repeater {
                        model: settings.relays
                        RelayRow {
                            required property var modelData
                            url: modelData.url
                            statusColor: modelData.status === "connected" ? Skin.live : modelData.status === "connecting" ? Skin.warn : Skin.danger
                            note: modelData.role === "yours" ? modelData.status : modelData.role + " · " + modelData.status
                            removable: modelData.role === "yours"
                            removeLabel: "Disconnect from " + modelData.url
                            onRemove: Session.removeRelay(modelData.url)
                        }
                    }

                    // ---- NIP-42 sign-in
                    SectionTitle { text: "Relay sign-in" }
                    Quiet { text: "Some relays ask who you are before they serve you or take your posts (often DM inboxes and paid relays). Signing in tells that relay your public key; your signer signs it. Nevermore only signs in where you allow it." }
                    readonly property var auth: JSON.parse(Session.relayAuthJson || "{}")
                    RowLayout {
                        spacing: 8
                        Repeater {
                            model: [ { label: "Only relays I allow", key: "allowed" }, { label: "Also my own relays", key: "mine" }, { label: "Any relay that asks", key: "any" } ]
                            SmallButton {
                                required property var modelData
                                text: modelData.label
                                checkable: true
                                checked: (parent.parent.auth.policy || "allowed") === modelData.key
                                onClicked: Session.setRelayAuthPolicy(modelData.key)
                                Accessible.name: "Sign in: " + modelData.label
                                background: Rectangle { implicitHeight: 34; implicitWidth: 170; radius: Skin.pill > 0 ? 17 : 0
                                    color: parent.checked ? Skin.accent : "transparent"
                                    border.width: parent.visualFocus ? 2 : 1; border.color: parent.visualFocus ? Skin.link : Skin.line }
                                contentItem: Text {
                                    textFormat: Text.PlainText; text: parent.text; color: parent.checked ? Skin.onAccent : Skin.text
                                    font.family: Skin.bodyFont; font.pixelSize: 13
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                    Quiet {
                        text: (parent.auth.policy || "allowed") === "any"
                            ? "Every relay that asks learns your public key, and can link what you read there to you. Relays you don't know can use that to track you across sessions."
                            : (parent.auth.policy === "mine"
                                ? "Signs in to the relays in your relay lists (outbox, inbox, DM and search) and the ones above. Other relays wait for you to allow them below."
                                : "Allow relays one at a time below, when they ask.")
                        color: (parent.auth.policy || "allowed") === "any" ? Skin.warn : Skin.textMuted
                    }
                    Quiet {
                        visible: (parent.auth.requests || []).length === 0 && (parent.auth.allowed || []).length === 0
                        text: "No relay has asked yet."
                    }
                    Repeater {
                        model: parent.auth.requests || []
                        RowLayout {
                            required property string modelData
                            Layout.fillWidth: true
                            spacing: 8
                            Text { Layout.fillWidth: true; text: modelData + " asked you to sign in"; textFormat: Text.PlainText; elide: Text.ElideMiddle
                                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13 }
                            SmallButton { text: "Allow"; onClicked: Session.setRelayAuth(modelData, true) }
                        }
                    }
                    Repeater {
                        model: parent.auth.allowed || []
                        RowLayout {
                            required property string modelData
                            Layout.fillWidth: true
                            spacing: 8
                            Text { Layout.fillWidth: true; text: modelData + " · allowed"; textFormat: Text.PlainText; elide: Text.ElideMiddle
                                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
                            SmallButton { text: "Stop"; onClicked: Session.setRelayAuth(modelData, false) }
                        }
                    }

                    // ---- Tor / SOCKS5
                    SectionTitle { text: "Proxy (Tor)" }
                    Quiet { text: "Route connections through a SOCKS5 proxy, such as Tor at 127.0.0.1:9050. \"Everything\" covers relays, pictures, link previews, uploads, GIF search and wallet lookups, with names looked up by the proxy. Audio rooms and live video can't use a SOCKS proxy and connect directly. Changes apply after you restart Nevermore." }
                    readonly property var net: JSON.parse(Session.networkJson || "{}")
                    Component.onCompleted: Session.loadNetwork()
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: [{ key: "off", label: "Off" }, { key: "all", label: "Everything" }, { key: "onion", label: ".onion relays only" }]
                            SmallButton {
                                required property var modelData
                                text: (parent.parent.net.mode === modelData.key ? "● " : "") + modelData.label
                                onClicked: Session.setNetwork(modelData.key, proxyField.text.length > 0 ? proxyField.text : "127.0.0.1:9050")
                                Accessible.name: "Proxy: " + modelData.label
                            }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: proxyField
                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            text: parent.parent.net.proxy || ""
                            placeholderText: "127.0.0.1:9050"
                            placeholderTextColor: Skin.textMuted
                            color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: proxyField.activeFocus ? 2 : 1; border.color: proxyField.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: "Proxy address (ip:port)"
                        }
                        SmallButton { text: "Save"; onClicked: Session.setNetwork(parent.parent.net.mode || "off", proxyField.text) }
                    }
                    Quiet {
                        visible: Session.networkError.length > 0
                        text: Session.networkError
                        color: Skin.dangerText
                    }
                    Quiet {
                        readonly property var n: parent.net
                        visible: n.mode !== undefined && (n.mode !== n.running || n.proxy !== n.runningProxy)
                        text: "Saved. Restart Nevermore to use it (in use now: " + (n.running === "all" ? "everything through " + n.runningProxy : n.running === "onion" ? ".onion relays through " + n.runningProxy : "no proxy") + ")."
                    }
                }
                Item { Layout.preferredHeight: 16 }
            }
        }
        }
    }
}
