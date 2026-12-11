import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Top of a profile column: picture, name, about, follow button.
Item {
    id: header
    property string pubkey: ""
    implicitHeight: body.implicitHeight + 28

    Profile { id: profile; Component.onCompleted: load(header.pubkey) }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20; topMargin: 14 }
        spacing: 8

        RowLayout {
            spacing: 12
            Rectangle {
                width: 56; height: 56
                radius: Skin.avatarRound ? 28 : 4
                color: Skin.surfaceRaised
                clip: true
                Text {
                    anchors.centerIn: parent
                    visible: avatar.status !== Image.Ready
                    text: (profile.name || "?").charAt(0).toUpperCase()
                    color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 24
                }
                // Profile pictures load like other media: only for people you follow.
                Image {
                    id: avatar
                    anchors.fill: parent
                    source: (profile.followed || profile.isMe) ? profile.picture : ""
                    sourceSize.width: 112
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    Accessible.role: Accessible.Graphic
                    Accessible.name: "Profile picture"
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    text: profile.name.length > 0 ? profile.name : "Unnamed"
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Skin.text
                    font.family: Skin.displayFont
                    font.pixelSize: Skin.titleSize - 6
                    font.weight: Skin.titleWeight
                }
                Text {
                    Layout.fillWidth: true
                    text: profile.nip05.length > 0 ? profile.nip05 : profile.npub
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    color: Skin.textMuted
                    font.family: Skin.monoFont
                    font.pixelSize: 11
                }
            }
            Button {
                id: followButton
                visible: !profile.isMe
                enabled: !profile.busy
                text: profile.busy ? "…" : (profile.followed ? "Following" : "Follow")
                onClicked: profile.toggleFollow()
                Accessible.name: profile.followed ? "Unfollow" : "Follow"
                contentItem: Text { text: followButton.text; color: profile.followed ? Skin.text : Skin.onAccent
                    font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 96; implicitHeight: 34; radius: Skin.pill > 0 ? 17 : 0
                    color: profile.followed ? "transparent" : Skin.accent
                    border.width: followButton.visualFocus ? 2 : (profile.followed ? 1 : 0)
                    border.color: followButton.visualFocus ? Skin.link : Skin.line }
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
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            visible: profile.website.length > 0
            text: profile.website.replace(/^https?:\/\//, "")
            color: Skin.link
            font.family: Skin.bodyFont
            font.pixelSize: 13
            TapHandler { onTapped: Qt.openUrlExternally(profile.website) }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
    }
}
