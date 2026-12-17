import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Top of a profile column: picture, name, about, follow button.
Item {
    id: header
    function hostOf(u) { const m = /^https?:\/\/([^\/?#]+)/.exec(u); return m ? m[1] : "an unknown server" }
    property string pubkey: ""
    property string tab: "notes"
    readonly property alias profileObject: profile
    signal openProfile(string hex)
    signal tabSelected(string key)
    signal openLink(string link)
    implicitHeight: body.implicitHeight + (compact ? 14 : 28) + bannerHeight
    /// Scrolled into their posts: a slim bar (picture, name, follow, tabs).
    /// Warnings about compromised keys stay.
    property bool compact: false
    /// The whole bio, not just its first lines.
    property bool bioOpen: false

    // Banner across the top; loads under the same rule as pictures.
    readonly property bool showBanner: !compact && profile.banner.length > 0 && (profile.followed || profile.loadsMedia || profile.isMe || MediaPrefs.strangerMedia)
    readonly property int bannerHeight: showBanner ? Math.round(Math.min(width / 3, 160)) : 0

    // Their Ditto profile theme, scoped to this header (Settings › Media).
    readonly property var theme: MediaPrefs.profileThemes && profile.themeJson.length > 0 ? JSON.parse(profile.themeJson) : null
    readonly property color fg: theme ? theme.text : Skin.text
    readonly property color fgMuted: theme ? Qt.rgba(Qt.color(theme.text).r, Qt.color(theme.text).g, Qt.color(theme.text).b, 0.7) : Skin.textMuted
    readonly property color accent: theme ? theme.primary : Skin.link
    readonly property string titleFont: theme && theme.title_font ? theme.title_font : Skin.displayFont
    readonly property string bodyFont: theme && theme.body_font ? theme.body_font : Skin.bodyFont

    Rectangle {
        anchors.fill: parent
        visible: header.theme !== null
        color: header.theme ? header.theme.background : "transparent"
        clip: true
        Image {
            anchors.fill: parent
            visible: header.theme !== null && !!header.theme.background_url && (profile.followed || profile.loadsMedia || profile.isMe || MediaPrefs.strangerMedia)
            source: visible ? header.theme.background_url : ""
            fillMode: header.theme && header.theme.background_mode === "tile" ? Image.Tile : Image.PreserveAspectCrop
            asynchronous: true
            opacity: 0.35
        }
    }

    Profile { id: profile; Component.onCompleted: load(header.pubkey) }

    Rectangle {
        id: bannerBox
        visible: header.showBanner
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: header.bannerHeight
        color: Skin.inset
        clip: true
        Image {
            id: bannerImg
            anchors.fill: parent
            source: header.showBanner ? profile.banner : ""
            sourceSize.width: 1200
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            cache: true
            opacity: status === Image.Ready ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 150 } }
        }
        // A slight shade at the bottom edge.
        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: parent.height / 2
            gradient: Gradient {
                GradientStop { position: 0; color: "transparent" }
                GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.35) }
            }
        }
    }
    ProfileEditor { id: profileEditor; profile: profile }
    VouchDialog { id: vouchDialog; profile: profile; personName: profile.attest === "migrated" ? profile.attestOtherName : profile.name }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20; topMargin: (header.compact ? 8 : 14) + header.bannerHeight
                  bottomMargin: header.compact ? 6 : 20 }
        spacing: 8

        RowLayout {
            id: nameRow
            Layout.fillWidth: true
            spacing: 12
            Avatar {
                id: headerAvatar
                size: header.compact ? 32 : 56
                url: profile.picture
                shape: profile.shape
                name: profile.name
                // Profile pictures load like other media: only for people you
                // follow, or when you tap to load this one.
                property string tappedFor: ""
                readonly property bool canTap: !allowed && profile.picture.length > 0
                allowed: profile.followed || profile.loadsMedia || profile.isMe || MediaPrefs.strangerMedia
                    || (tappedFor.length > 0 && tappedFor === profile.picture)
                ToolTip.visible: canTap && avatarHover.hovered
                ToolTip.text: "Load picture (contacts " + header.hostOf(profile.picture) + ")"
                HoverHandler { id: avatarHover; enabled: headerAvatar.canTap; cursorShape: Qt.PointingHandCursor }
                TapHandler { enabled: headerAvatar.canTap; onTapped: headerAvatar.tappedFor = profile.picture }
                // Test hook (--signtest=1): rename yourself, to show the
                // confirmation that comes before signing a sensitive change.
                Timer {
                    running: profile.isMe && profile.fieldsJson.length > 2 && header.Window.window && header.Window.window.arg && header.Window.window.arg("signtest") === "1"
                    interval: 1500
                    onTriggered: { const f = JSON.parse(profile.fieldsJson); f.name = "Not Derek"; f.website = ""; profile.save(JSON.stringify(f)) }
                }
                // Test hook (--tap=avatar): tap it once the profile has loaded.
                Timer {
                    running: headerAvatar.canTap && header.Window.window && header.Window.window.arg && header.Window.window.arg("tap") === "avatar"
                    interval: 1500
                    onTriggered: headerAvatar.tappedFor = profile.picture
                }
                Accessible.role: canTap ? Accessible.Button : Accessible.Graphic
                Accessible.name: canTap ? "Load profile picture" : "Profile picture"
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    text: profile.name.length > 0 ? profile.name : "Unnamed"
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: header.fg
                    font.family: header.titleFont
                    font.pixelSize: Math.max(Skin.titleSize - 6, Skin.bodySize + 3)
                    font.weight: Skin.titleWeight
                }
                Text {
                    visible: !header.compact
                    Layout.fillWidth: true
                    text: profile.nip05.length > 0 ? profile.nip05 : profile.npub
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    color: header.fgMuted
                    font.family: Skin.monoFont
                    font.pixelSize: 11
                }
                // Where they sit in your web of trust.
                Text {
                    visible: !header.compact && profile.trustChip.length > 0
                    Layout.fillWidth: true
                    text: profile.trustChip
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: profile.trustWarn ? Skin.dangerText : header.fgMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                    Accessible.name: "Trust: " + profile.trustChip
                }
            }
            // The actions sit beside the name when there's room, else
            // on their own line (so the name isn't cut short).
            RowLayout {
                id: actions
                parent: header.width >= 520 || header.compact ? nameRow : actionRow
                Layout.alignment: Qt.AlignRight
                spacing: 8
                IconButton {
                    visible: !profile.isMe
                    iconPath: "M5 12h.01M12 12h.01M19 12h.01"
                    label: "More"
                    onClicked: profileMenu.popup()
                    PopMenu {
                        id: profileMenu
                        PopItem {
                            text: profile.muted ? "Unmute" : "Mute"
                            onTriggered: profile.muted ? Actions.unmute("person", profile.pubkey) : Actions.mute("person", profile.pubkey, true)
                        }
                        PopItem { danger: true; text: "Report…"; onTriggered: header.Window.window.openReport(profile.pubkey, "", profile.name) }
                        PopSeparator {}
                        PopItem { text: "Copy npub"; onTriggered: header.Window.window.copyText(Nav.link("npub", profile.pubkey)) }
                    }
                }
                Button {
                    id: editButton
                    visible: profile.isMe
                    text: "Edit profile"
                    onClicked: profileEditor.edit()
                    contentItem: Text {
                        textFormat: Text.PlainText; text: editButton.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 110; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                        border.width: editButton.visualFocus ? 2 : 1; border.color: editButton.visualFocus ? Skin.link : Skin.line }
                }
                IconButton {
                    visible: !profile.isMe
                    iconPath: Icons.messages
                    label: "Message"
                    onClicked: header.openLink("dm:" + profile.pubkey)
                }
                Button {
                    id: followButton
                    visible: !profile.isMe
                    enabled: !profile.busy
                    text: profile.busy ? "…" : (profile.followed ? "Following" : "Follow")
                    onClicked: profile.toggleFollow()
                    Accessible.name: profile.followed ? "Unfollow" : "Follow"
                    contentItem: Text {
                        textFormat: Text.PlainText; text: followButton.text; color: profile.followed ? Skin.text : Skin.onAccent
                        font.family: header.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 96; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0
                        color: profile.followed ? "transparent" : Skin.accent
                        border.width: followButton.visualFocus ? 2 : (profile.followed ? 1 : 0)
                        border.color: followButton.visualFocus ? Skin.link : Skin.line }
                }
            }
        }
        RowLayout {
            id: actionRow
            Layout.fillWidth: true
            visible: header.width < 520 && !header.compact
            Item { Layout.fillWidth: true }
        }

        // Attestations: compromised or migrated keys, vouched for by your network.
        Rectangle {
            Layout.fillWidth: true
            // Folded away with the rest when compact, unless it's a warning.
            visible: profile.attest.length > 0 && (!header.compact || profile.attest !== "migratedFrom")
            implicitHeight: attestBody.implicitHeight + 24
            radius: Skin.radius / 2
            readonly property bool warning: profile.attest !== "migratedFrom"
            color: warning ? Skin.dangerSurface : Qt.alpha(Skin.accent, 0.12)
            border.width: 1
            border.color: warning ? Skin.danger : Skin.accent
            Accessible.role: Accessible.AlertMessage
            Accessible.name: attestTitle.text + ". " + attestText.text

            ColumnLayout {
                id: attestBody
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
                spacing: 6
                Text {
                    textFormat: Text.PlainText
                    id: attestTitle
                    Layout.fillWidth: true
                    font.family: header.bodyFont
                    font.pixelSize: Skin.bodySize
                    font.weight: Font.DemiBold
                    color: parent.parent.warning ? Skin.dangerText : Skin.text
                    text: profile.attest === "migrated" ? "This key is compromised"
                        : profile.attest === "compromised" ? "This key is compromised"
                        : profile.attest === "migratedFrom" ? "✓ Vouched as a new key"
                        : "Disputed key change"
                }
                Text {
                    id: attestText
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    color: header.fg
                    font.family: header.bodyFont
                    font.pixelSize: Skin.bodySize - 1
                    readonly property string people: profile.attestCount === 1 ? "1 person you follow" : profile.attestCount + " people you follow"
                    text: profile.attest === "migrated"
                          ? people + " vouched that they moved to a new account (" + profile.attestOtherName + ")"
                            + (profile.attestSince.length > 0 ? ", compromised " + profile.attestSince : "") + ". Treat new posts from this key with suspicion."
                        : profile.attest === "compromised"
                          ? people + " say this key was compromised" + (profile.attestSince.length > 0 ? " " + profile.attestSince : "") + ". No new account has been vouched for yet."
                        : profile.attest === "migratedFrom"
                          ? people + " vouched that this is the new account of " + profile.attestOtherName + "."
                        : "People you follow disagree about whether this key really moved to or from " + profile.attestOtherName + "."
                }
                Text {
                    Layout.fillWidth: true
                    visible: profile.attestNames.length > 0
                    text: "Vouched by " + profile.attestNames + (profile.attestCount > 3 ? " and " + (profile.attestCount - 3) + " more" : "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: header.fgMuted
                    font.family: header.bodyFont
                    font.pixelSize: 12
                }
                Flow {
                Layout.fillWidth: true
                spacing: 8
                Button {
                    id: gotoNew
                    visible: profile.attestOther.length > 0 && profile.attest !== "disputed"
                    text: profile.attest === "migrated" ? "Go to new account" : "See previous account"
                    onClicked: header.openProfile(profile.attestOther)
                    contentItem: Text {
                        textFormat: Text.PlainText; text: gotoNew.text; color: profile.attest === "migrated" ? Skin.onAccent : Skin.text
                        font.family: header.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 160; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0
                        color: profile.attest === "migrated" ? Skin.accent : "transparent"
                        border.width: gotoNew.visualFocus ? 2 : (profile.attest === "migrated" ? 0 : 1)
                        border.color: gotoNew.visualFocus ? Skin.link : Skin.line }
                }
                // Vouch (after checking with them), or take a vouch back.
                Button {
                    id: vouchToggle
                    visible: profile.myVouch !== "self" && (profile.attest === "migrated" || profile.attest === "migratedFrom")
                    enabled: !profile.busy
                    text: profile.myVouch === "valid" ? "Revoke my vouch" : "Vouch…"
                    onClicked: profile.myVouch === "valid" ? profile.attestMigration("revoked", "Revoked.") : vouchDialog.open()
                    contentItem: Text {
                        textFormat: Text.PlainText; text: vouchToggle.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 130; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                        border.width: vouchToggle.visualFocus ? 2 : 1; border.color: vouchToggle.visualFocus ? Skin.link : Skin.line }
                }
                // One change to your follow list: the new key in, this one out.
                Button {
                    id: switchFollow
                    visible: profile.attest === "migrated" && profile.followed && profile.myVouch !== "self"
                    enabled: !profile.busy
                    text: "Follow new, unfollow old"
                    onClicked: profile.switchFollow()
                    Accessible.description: "Follows " + profile.attestOtherName + " and unfollows this key in one change"
                    contentItem: Text {
                        textFormat: Text.PlainText; text: switchFollow.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 170; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                        border.width: switchFollow.visualFocus ? 2 : 1; border.color: switchFollow.visualFocus ? Skin.link : Skin.line }
                }
                Button {
                    id: viewClaim
                    visible: profile.attestClaim.length > 0 && profile.attest !== "disputed"
                    text: "View claim"
                    onClicked: header.openLink("thread:" + profile.attestClaim)
                    contentItem: Text {
                        textFormat: Text.PlainText; text: viewClaim.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 110; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                        border.width: viewClaim.visualFocus ? 2 : 1; border.color: viewClaim.visualFocus ? Skin.link : Skin.line }
                }
                }
            }
        }

        Text {
            id: bio
            Layout.fillWidth: true
            visible: profile.about.length > 0 && !header.compact
            text: profile.about
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            // A long bio shows its first lines; "Show more" opens the rest.
            maximumLineCount: header.bioOpen ? 200 : 3
            elide: Text.ElideRight
            color: header.fg
            font.family: header.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            visible: bio.visible && (bio.truncated || header.bioOpen)
            textFormat: Text.PlainText
            text: header.bioOpen ? "Show less" : "Show more"
            color: header.accent
            font.family: header.bodyFont
            font.pixelSize: 13
            Accessible.role: Accessible.Button
            Accessible.name: text
            TapHandler { onTapped: header.bioOpen = !header.bioOpen }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
        Text {
            textFormat: Text.PlainText
            visible: profile.website.length > 0 && !header.compact
            text: profile.website.replace(/^https?:\/\//, "")
            color: Skin.link
            font.family: header.bodyFont
            font.pixelSize: 13
            TapHandler { onTapped: Qt.openUrlExternally(profile.website) }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
        // Tabs: always-on ones, plus optional ones they have content for.
        Flickable {
            id: tabStrip
            function show(item) {
                if (item.x < contentX) contentX = item.x
                else if (item.x + item.width > contentX + width) contentX = Math.min(contentWidth - width, item.x + item.width - width)
            }
            Layout.fillWidth: true
            Layout.topMargin: 4
            implicitHeight: tabRow.implicitHeight
            contentWidth: tabRow.implicitWidth
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Row {
                id: tabRow
                spacing: 6
                Repeater {
                    model: profile.tabsJson.length > 0 ? JSON.parse(profile.tabsJson) : []
                    Chip {
                        id: tabChip
                        required property var modelData
                        text: modelData.label
                        checked: header.tab === modelData.key
                        // Keep the selected tab in view.
                        onCheckedChanged: if (checked) tabStrip.show(tabChip)
                        Component.onCompleted: if (checked) Qt.callLater(() => tabStrip.show(tabChip))
                        onClicked: { checked = Qt.binding(() => header.tab === modelData.key); header.tabSelected(modelData.key) }
                    }
                }
            }
        }
    }
}
