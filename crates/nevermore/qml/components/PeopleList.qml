import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Following / Followers on a profile. People you know come first.
ListView {
    id: people
    property var profile: null
    property string which: "following"
    signal openProfile(string hex)
    readonly property var rows: profile && profile.peopleJson.length > 0 ? JSON.parse(profile.peopleJson) : []

    property bool requested: false
    // Wait until the profile knows whose it is.
    readonly property bool ready: !!profile && profile.pubkey.length > 0
    function request() { if (ready && !requested) { requested = true; profile.loadPeople(which) } }
    Component.onCompleted: request()
    onReadyChanged: request()
    clip: true
    model: rows
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

    header: Text {
        textFormat: Text.PlainText
        width: people.width
        padding: 16
        wrapMode: Text.Wrap
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 13
        text: !people.requested || people.profile.peopleLoading ? "Looking on their relays…"
            : people.rows.length === 0 ? (people.which === "following" ? "Not following anyone yet." : "No followers found on these relays.")
            : people.rows.length + (people.profile.peopleCapped ? "+ " : " ") + (people.which === "following" ? "following" : (people.rows.length === 1 ? "follower" : "followers"))
              + (people.which === "followers" ? " (that these relays know of)" : "")
    }
    delegate: ItemDelegate {
        required property var modelData
        width: ListView.view.width
        height: 60
        leftPadding: 16
        rightPadding: 16
        onClicked: people.openProfile(modelData.pubkey)
        background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
        Accessible.name: (modelData.name || "Unnamed") + (modelData.you_follow ? ", you follow" : "") + (modelData.follows_you ? ", follows you" : "")
        contentItem: RowLayout {
            spacing: 12
            Avatar {
                size: 36
                url: modelData.picture
                name: modelData.name
                allowed: modelData.you_follow || MediaPrefs.strangerMedia
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                Text {
                    Layout.fillWidth: true
                    text: modelData.name.length > 0 ? modelData.name : modelData.pubkey.slice(0, 12) + "…"
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Skin.text
                    font.family: Skin.bodyFont
                    font.pixelSize: 14
                }
                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: [modelData.is_you ? "You" : "", modelData.you_follow ? "You follow" : "", modelData.follows_you ? "Follows you" : "", modelData.nip05]
                        .filter(t => t.length > 0).join(" · ")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
            }
            Text {
                textFormat: Text.PlainText
                visible: !modelData.you_follow && !modelData.is_you
                text: modelData.rank > 0 ? "trust " + modelData.rank : "outside your network"
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 11
            }
        }
    }
}
