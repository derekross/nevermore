import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Top of a profile column: picture, name, about, follow button.
Item {
    id: header
    property string pubkey: ""
    signal openProfile(string hex)
    implicitHeight: body.implicitHeight + 28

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
            visible: header.theme !== null && !!header.theme.background_url && (profile.followed || profile.isMe || MediaPrefs.strangerMedia)
            source: visible ? header.theme.background_url : ""
            fillMode: header.theme && header.theme.background_mode === "tile" ? Image.Tile : Image.PreserveAspectCrop
            asynchronous: true
            opacity: 0.35
        }
    }

    Profile { id: profile; Component.onCompleted: load(header.pubkey) }
    ProfileEditor { id: profileEditor; profile: profile }
    VouchDialog { id: vouchDialog; profile: profile; personName: profile.attest === "migrated" ? profile.attestOtherName : profile.name }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20; topMargin: 14 }
        spacing: 8

        RowLayout {
            spacing: 12
            Avatar {
                size: 56
                url: profile.picture
                shape: profile.shape
                name: profile.name
                // Profile pictures load like other media: only for people you follow.
                allowed: profile.followed || profile.isMe || MediaPrefs.strangerMedia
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
                    Layout.fillWidth: true
                    text: profile.nip05.length > 0 ? profile.nip05 : profile.npub
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    color: header.fgMuted
                    font.family: Skin.monoFont
                    font.pixelSize: 11
                }
            }
            IconButton {
                visible: !profile.isMe
                iconPath: "M5 12h.01M12 12h.01M19 12h.01"
                label: "More"
                onClicked: profileMenu.popup()
                Menu {
                    id: profileMenu
                    MenuItem {
                        text: profile.muted ? "Unmute" : "Mute"
                        onTriggered: profile.muted ? Actions.unmute("person", profile.pubkey) : Actions.mute("person", profile.pubkey, true)
                    }
                    MenuItem { text: "Report…"; onTriggered: header.Window.window.openReport(profile.pubkey, "", profile.name) }
                    MenuSeparator {}
                    MenuItem { text: "Copy npub"; onTriggered: header.Window.window.copyText(Nav.link("npub", profile.pubkey)) }
                }
            }
            Button {
                id: editButton
                visible: profile.isMe
                text: "Edit profile"
                onClicked: profileEditor.edit()
                contentItem: Text { text: editButton.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 110; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                    border.width: editButton.visualFocus ? 2 : 1; border.color: editButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: followButton
                visible: !profile.isMe
                enabled: !profile.busy
                text: profile.busy ? "…" : (profile.followed ? "Following" : "Follow")
                onClicked: profile.toggleFollow()
                Accessible.name: profile.followed ? "Unfollow" : "Follow"
                contentItem: Text { text: followButton.text; color: profile.followed ? Skin.text : Skin.onAccent
                    font.family: header.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 96; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0
                    color: profile.followed ? "transparent" : Skin.accent
                    border.width: followButton.visualFocus ? 2 : (profile.followed ? 1 : 0)
                    border.color: followButton.visualFocus ? Skin.link : Skin.line }
            }
        }

        // Attestations: compromised or migrated keys, vouched for by your network.
        Rectangle {
            Layout.fillWidth: true
            visible: profile.attest.length > 0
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
                RowLayout {
                spacing: 8
                Button {
                    id: gotoNew
                    visible: profile.attestOther.length > 0 && profile.attest !== "disputed"
                    text: profile.attest === "migrated" ? "Go to new account" : "See previous account"
                    onClicked: header.openProfile(profile.attestOther)
                    contentItem: Text { text: gotoNew.text; color: profile.attest === "migrated" ? Skin.onAccent : Skin.text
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
                    contentItem: Text { text: vouchToggle.text; color: header.fg; font.family: header.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 130; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                        border.width: vouchToggle.visualFocus ? 2 : 1; border.color: vouchToggle.visualFocus ? Skin.link : Skin.line }
                }
                }
            }
        }

        // Badges (NIP-58), verified: issued by the badge's author to this person.
        Flow {
            Layout.fillWidth: true
            spacing: 6
            visible: profile.badgesJson.length > 2
            Repeater {
                model: profile.badgesJson.length > 0 ? JSON.parse(profile.badgesJson) : []
                Rectangle {
                    required property var modelData
                    width: 28; height: 28
                    radius: 14
                    color: Skin.surfaceRaised
                    border.width: 1
                    border.color: Skin.line
                    clip: true
                    Image {
                        anchors.fill: parent
                        anchors.margins: 2
                        // Badge art follows the media privacy rule.
                        source: modelData.image.length > 0 && (profile.followed || profile.isMe || MediaPrefs.strangerMedia) ? modelData.image : ""
                        sourceSize.width: 56
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                    }
                    Text {
                        anchors.centerIn: parent
                        visible: parent.children[0].status !== Image.Ready
                        text: "★"
                        color: header.accent
                        font.pixelSize: 13
                    }
                    HoverHandler { id: badgeHover }
                    ToolTip.visible: badgeHover.hovered
                    ToolTip.text: modelData.name + (modelData.description.length > 0 ? " — " + modelData.description : "")
                    Accessible.role: Accessible.Graphic
                    Accessible.name: "Badge: " + modelData.name
                }
            }
        }
        Text {
            Layout.fillWidth: true
            visible: profile.about.length > 0
            text: profile.about
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 6
            elide: Text.ElideRight
            color: header.fg
            font.family: header.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            visible: profile.website.length > 0
            text: profile.website.replace(/^https?:\/\//, "")
            color: Skin.link
            font.family: header.bodyFont
            font.pixelSize: 13
            TapHandler { onTapped: Qt.openUrlExternally(profile.website) }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
    }
}
