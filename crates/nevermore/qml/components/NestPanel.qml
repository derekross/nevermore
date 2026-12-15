import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// An audio room (Nests): who's on stage and who's listening, and your
// controls. Joining is your choice; the microphone opens only on stage.
ColumnLayout {
    id: panel
    property string address: ""
    property bool trusted: false
    signal linkActivated(string link)
    spacing: 10

    Nest { id: nest }
    onAddressChanged: if (address.length > 0) nest.preview(address)
    readonly property bool inRoom: nest.state === "listening" || nest.state === "speaking" || nest.state === "joining"
    readonly property var stage: JSON.parse(nest.stageJson || "[]")
    readonly property var audience: JSON.parse(nest.audienceJson || "[]")
    /// " (in 3 hours)" before a planned start, "" otherwise.
    function untilStart() {
        const m = Math.round((nest.starts - Date.now() / 1000) / 60)
        if (m <= 0) return ""
        if (m < 60) return " (in " + m + (m === 1 ? " minute)" : " minutes)")
        const h = Math.round(m / 60)
        if (h < 48) return " (in " + h + (h === 1 ? " hour)" : " hours)")
        return " (in " + Math.round(h / 24) + " days)"
    }
    Component.onDestruction: nest.leave()

    component PillButton: Button {
        id: pb
        property bool primary: false
        property bool danger: false
        contentItem: Text {
            textFormat: Text.PlainText; text: pb.text; color: pb.primary ? Skin.onAccent : pb.danger ? Skin.dangerText : Skin.text
            font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: pb.primary ? Font.DemiBold : Font.Normal
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        background: Rectangle { implicitHeight: 34; implicitWidth: pb.contentItem.implicitWidth + 28
            radius: Skin.pill > 0 ? 17 : 2
            color: pb.primary ? Skin.accent : "transparent"
            border.width: pb.visualFocus ? 2 : (pb.primary ? 0 : 1)
            border.color: pb.visualFocus ? Skin.link : pb.danger ? Skin.danger : Skin.line }
    }

    // A person: avatar, name, a ring while they speak.
    component Person: ColumnLayout {
        id: person
        property var who: ({})
        property bool onStage: true
        spacing: 4
        Layout.preferredWidth: onStage ? 76 : 58
        Item {
            Layout.alignment: Qt.AlignHCenter
            implicitWidth: person.onStage ? 60 : 42
            implicitHeight: implicitWidth
            Rectangle {
                anchors.fill: parent
                anchors.margins: -4
                radius: width / 2
                color: "transparent"
                border.width: 3
                border.color: Skin.accent
                visible: !!person.who.speaking
                opacity: visible ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 120 } }
            }
            Avatar {
                anchors.fill: parent
                size: parent.width
                url: person.who.picture || ""
                name: person.who.name || ""
                // Each person by themselves: a host you follow doesn't
                // vouch for everyone who walks into the room.
                allowed: panel.trusted && (!!person.who.followed || MediaPrefs.strangerMedia)
                opacity: person.onStage && person.who.online === false ? 0.45 : 1
            }
            Text { textFormat: Text.PlainText; visible: !!person.who.hand; anchors.right: parent.right; anchors.top: parent.top; text: "✋"; font.pixelSize: 14 }
            Text { textFormat: Text.PlainText; visible: !!person.who.muted && person.onStage; anchors.right: parent.right; anchors.bottom: parent.bottom; text: "🔇"; font.pixelSize: 12 }
            TapHandler { onTapped: personMenu.popupFor(person.who, person.onStage) }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: person.who.name || ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: person.onStage && (person.who.role === "host" || person.who.role === "admin")
            horizontalAlignment: Text.AlignHCenter
            text: person.who.role === "host" ? "Host" : "Admin"
            color: Skin.accent
            font.family: Skin.bodyFont
            font.pixelSize: 10
        }
    }

    Menu {
        id: personMenu
        property var who: ({})
        property bool onStage: false
        function popupFor(w, s) { who = w; onStage = s; popup() }
        MenuItem { text: "View profile"; onTriggered: panel.linkActivated("profile:" + personMenu.who.pubkey) }
        MenuItem { visible: nest.isHost && !personMenu.onStage; height: visible ? implicitHeight : 0
            text: "Invite to speak"; onTriggered: nest.setRole(personMenu.who.pubkey, "speaker") }
        MenuItem { visible: nest.isHost && personMenu.onStage && personMenu.who.role !== "host"; height: visible ? implicitHeight : 0
            text: "Move to the audience"; onTriggered: nest.setRole(personMenu.who.pubkey, "") }
    }

    // Not joined yet.
    ColumnLayout {
        Layout.fillWidth: true
        Layout.margins: 14
        visible: !panel.inRoom
        spacing: 10
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: nest.ended ? "This room has ended."
                : nest.planned ? "Scheduled for " + new Date(nest.starts * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) + panel.untilStart()
                    + (nest.isHost ? ". When it's time, press Go live: the room opens and you're on stage." : ". You can join once the host goes live.")
                : nest.state === "error" ? nest.error
                : "Listen in. The room's audio server sees your IP address while you're connected; it doesn't learn who you are."
            color: nest.state === "error" ? Skin.dangerText : Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 13
        }
        // Planned: the host starts it (or calls it off).
        RowLayout {
            visible: nest.planned && nest.isHost
            spacing: 12
            PillButton { text: "Go live now"; primary: true; onClicked: nest.goLive() }
            PillButton { text: "Cancel room"; danger: true; onClicked: endConfirm.open() }
        }
        Text {
            visible: nest.planned && nest.error.length > 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: nest.error
            color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 13
        }
        RowLayout {
            visible: !nest.ended && !nest.planned
            spacing: 12
            PillButton { text: "Join to listen"; primary: true; onClicked: nest.join(panel.address) }
            Toggle { text: "Show that I'm here"; checked: nest.present; onToggled: nest.setPresent(checked)
                Accessible.description: "Posts a presence note (kind 10312) so the host and others see you in the audience." }
        }
    }

    // The room: stage and audience (visible before joining too).
    ColumnLayout {
        Layout.fillWidth: true
        Layout.margins: 14
        visible: panel.inRoom || panel.stage.length > 0
        spacing: 12
        Text {
            textFormat: Text.PlainText
            text: nest.state === "joining" ? "Connecting…" : "On stage"
            visible: true
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12; font.weight: Font.DemiBold
        }
        Flow {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: panel.stage
                Person { required property var modelData; who: modelData; onStage: true }
            }
        }
        Text {
            textFormat: Text.PlainText
            visible: panel.audience.length > 0
            text: "Listening (" + panel.audience.length + ")"
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12; font.weight: Font.DemiBold
        }
        Flow {
            Layout.fillWidth: true
            visible: panel.audience.length > 0
            spacing: 8
            Repeater {
                model: panel.audience
                Person { required property var modelData; who: modelData; onStage: false }
            }
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: nest.error.length > 0
            wrapMode: Text.Wrap
            text: nest.error
            color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12
        }
        RowLayout {
            visible: panel.inRoom
            spacing: 8
            PillButton { text: "Leave"; onClicked: nest.leave() }
            PillButton { visible: !nest.canSpeak; text: nest.hand ? "Lower hand" : "✋ Raise hand"; onClicked: nest.setHand(!nest.hand) }
            PillButton { visible: nest.canSpeak && nest.state !== "speaking"; primary: true; text: "🎙 Speak"; onClicked: nest.setSpeaking(true) }
            PillButton { visible: nest.state === "speaking"; text: nest.muted ? "Unmute" : "Mute"; primary: nest.muted; onClicked: nest.setMuted(!nest.muted) }
            // Talking into a muted microphone.
            Text {
                textFormat: Text.PlainText
                visible: nest.state === "speaking" && nest.muted && nest.micActive
                text: "You're muted"
                color: Skin.dangerText
                font.family: Skin.bodyFont
                font.pixelSize: 12
                font.weight: Font.DemiBold
                Accessible.role: Accessible.AlertMessage
            }
            PillButton { visible: nest.state === "speaking" && !nest.isHost; text: "Back to the audience"; onClicked: nest.setSpeaking(false) }
            Item { Layout.fillWidth: true }
            PillButton { visible: nest.isHost; danger: true; text: "End room"; onClicked: endConfirm.open() }
        }
    }

    Dialog {
        id: endConfirm
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        title: nest.planned ? "Cancel this room?" : "End this room?"
        standardButtons: Dialog.Cancel | Dialog.Ok
        onAccepted: nest.endRoom()
        Text { textFormat: Text.PlainText; text: nest.planned ? "It's marked ended, so it no longer shows as upcoming." : "Everyone is disconnected and the room is marked ended."; color: Skin.text; font.family: Skin.bodyFont; wrapMode: Text.Wrap; width: 320 }
    }
}
