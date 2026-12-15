import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A profile's About tab: trust, badges, key-migration vouches, zaps, relays.
Flickable {
    id: aboutView
    // A plain Flickable, not a ScrollView: a ScrollView keeps sideways
    // wheel and touchpad scrolling, so the deck couldn't scroll over it.
    flickableDirection: Flickable.VerticalFlick
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}
    readonly property real availableWidth: width
    contentHeight: pageBody.y + pageBody.implicitHeight + 12
    property var profile: null
    signal openProfile(string hex)
    readonly property var a: profile && profile.aboutJson.length > 0 ? JSON.parse(profile.aboutJson) : null

    property bool requested: false
    // Wait until the profile knows whose it is.
    readonly property bool ready: !!profile && profile.pubkey.length > 0
    function request() { if (ready && !requested) { requested = true; profile.loadAbout() } }
    Component.onCompleted: request()
    onReadyChanged: request()
    clip: true
    contentWidth: availableWidth

    component Heading: Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        Layout.topMargin: 10
        color: Skin.text
        font.family: Skin.displayFont
        font.pixelSize: 16
        Accessible.role: Accessible.Heading
    }
    component Line: Text {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 13
    }

    ColumnLayout {
        id: pageBody
        width: aboutView.availableWidth - 32
        x: 16
        y: 12
        spacing: 6

        Line { visible: !aboutView.a; text: "Loading…" }
        Line { visible: !!aboutView.a && aboutView.a.loading; text: "Checking relays for zaps, vouches and badges…" }

        Heading { visible: !!aboutView.a; text: "Trust" }
        Line {
            visible: !!aboutView.a
            text: !aboutView.a ? "" :
                aboutView.a.relation === "you" ? "This is you." :
                aboutView.a.relation === "follow" ? "You follow them." :
                aboutView.a.relation === "network" ? aboutView.a.followed_by + (aboutView.a.followed_by === 1 ? " person" : " people") + " you follow follow them. Trust score " + aboutView.a.rank + "/100." :
                "Outside your network (nobody you follow follows them). Trust score " + aboutView.a.rank + "/100."
        }
        Line {
            visible: !!aboutView.a && aboutView.a.flagged_by > 0
            color: Skin.dangerText
            text: aboutView.a ? aboutView.a.flagged_by + (aboutView.a.flagged_by === 1 ? " person" : " people") + " you follow muted or reported them." : ""
        }
        Line {
            visible: !!aboutView.a && aboutView.a.relation !== "you"
            text: aboutView.a ? (aboutView.a.follows_you ? "Follows you. " : "") + "Follows " + aboutView.a.following_count + " people." : ""
        }
        Line {
            visible: !!aboutView.a && !!aboutView.a.first_seen
            text: aboutView.a && aboutView.a.first_seen ? "Oldest post seen: " + new Date(aboutView.a.first_seen * 1000).toLocaleDateString() : ""
        }

        Heading { visible: !!aboutView.a && (aboutView.a.verifies || []).length > 0; text: "Verifies" }
        Line {
            visible: !!aboutView.a && (aboutView.a.verifies || []).length > 0
            text: aboutView.a ? "Says they can check " + (aboutView.a.verifies || []).join(", ") + " for others." : ""
            color: Skin.text
        }
        Line {
            visible: !!aboutView.a && (aboutView.a.verifies_note || "").length > 0
            text: aboutView.a ? "“" + (aboutView.a.verifies_note || "") + "”" : ""
        }

        Heading { visible: !!aboutView.a && (aboutView.a.badges || []).length > 0; text: "Badges" }
        Repeater {
            model: aboutView.a ? (aboutView.a.badges || []) : []
            RowLayout {
                required property var modelData
                Layout.fillWidth: true
                spacing: 10
                Rectangle {
                    width: 32; height: 32; radius: 16
                    color: Skin.surfaceRaised; border.width: 1; border.color: Skin.line; clip: true
                    // (Not fetched at all for a stranger: an image that's only
                    // hidden is still loaded, and tells its server you looked.)
                    Image { anchors.fill: parent; fillMode: Image.PreserveAspectCrop; asynchronous: true
                        readonly property bool allowed: (aboutView.profile.followed || aboutView.profile.isMe || MediaPrefs.strangerMedia) && (modelData.image || "").startsWith("https://")
                        source: allowed ? modelData.image : ""
                        sourceSize: Qt.size(64, 64); visible: allowed }
                }
                Line { text: modelData.name + (modelData.description.length > 0 ? " — " + modelData.description : ""); color: Skin.text }
            }
        }

        Heading { visible: !!aboutView.a && (aboutView.a.vouches_received.length + aboutView.a.vouches_given.length) > 0; text: "Key-migration vouches" }
        Repeater {
            model: aboutView.a ? aboutView.a.vouches_received : []
            Line {
                required property var modelData
                text: modelData.by_name + " marked this key " + modelData.state + (modelData.note.length > 0 ? ": “" + modelData.note + "”" : "")
                TapHandler { onTapped: aboutView.openProfile(modelData.by) }
            }
        }
        Repeater {
            model: aboutView.a ? aboutView.a.vouches_given : []
            Line {
                required property var modelData
                text: "Vouched (" + modelData.state + ") for " + (modelData.about_name || "a key") + (modelData.note.length > 0 ? ": “" + modelData.note + "”" : "")
                TapHandler { onTapped: if (modelData.about.length > 0) aboutView.openProfile(modelData.about) }
            }
        }

        Heading { visible: !!aboutView.a; text: "Zaps" }
        Line {
            visible: !!aboutView.a
            text: !aboutView.a ? "" : aboutView.a.zaps_received === 0 ? "No zap receipts found."
                : aboutView.a.sats_received.toLocaleString(Qt.locale(), "f", 0) + " sats in their last " + aboutView.a.zaps_received + " zaps received."
        }

        Heading { visible: !!aboutView.a && (aboutView.a.write_relays.length + aboutView.a.read_relays.length) > 0; text: "Relays" }
        Line { visible: !!aboutView.a && aboutView.a.write_relays.length > 0; text: aboutView.a ? "Posts to: " + aboutView.a.write_relays.join(", ") : "" }
        Line { visible: !!aboutView.a && aboutView.a.read_relays.length > 0; text: aboutView.a ? "Reads from: " + aboutView.a.read_relays.join(", ") : "" }
        Item { Layout.preferredHeight: 16 }
    }
}
