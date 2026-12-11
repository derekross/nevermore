import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Vouch that someone moved to a new key, after checking with them. A vouch is
// only worth the checking behind it, so this asks how you checked.
Popup {
    id: dialog
    property var profile: null       // the Profile object of the banner
    property string personName: ""
    signal done()

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(560, parent.width - 48)
    modal: true
    focus: true
    padding: 20
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    property string how: ""
    onOpened: { how = ""; note.text = "" }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: "Vouch for " + dialog.personName + "'s new key"
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            wrapMode: Text.Wrap
            Accessible.role: Accessible.Heading
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: "Only vouch after checking with them outside Nostr. Anyone who follows you will see your name on this. You can revoke it later."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text { textFormat: Text.PlainText; text: "How did you check?"; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize }
        Repeater {
            model: ["Met in person", "Voice or video call", "Asked something only they would know"]
            RadioButton {
                id: choice
                required property string modelData
                text: modelData
                checked: dialog.how === modelData
                onToggled: dialog.how = modelData
                contentItem: Text {
                    textFormat: Text.PlainText; leftPadding: choice.indicator.width + 8; text: choice.text; color: Skin.text
                    font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1; verticalAlignment: Text.AlignVCenter }
            }
        }
        TextField {
            id: note
            Layout.fillWidth: true
            placeholderText: "Optional note, e.g. \"at BitFest\""
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 14
            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                border.width: note.activeFocus ? 2 : 1; border.color: note.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Note"
        }
        RowLayout {
            spacing: 10
            Button {
                id: falseButton
                text: "This claim is false"
                onClicked: { dialog.profile.attestMigration("invalid", note.text); dialog.close(); dialog.done() }
                contentItem: Text { textFormat: Text.PlainText; text: falseButton.text; color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 13 }
                background: Rectangle { color: "transparent"; border.width: falseButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
            Item { Layout.fillWidth: true }
            Button {
                id: cancelVouch
                text: "Cancel"
                onClicked: dialog.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelVouch.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancelVouch.visualFocus ? 2 : 1; border.color: cancelVouch.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: vouchButton
                enabled: dialog.how.length > 0
                text: "Vouch"
                onClicked: {
                    const words = dialog.how + (note.text.length > 0 ? ": " + note.text : "") + "."
                    dialog.profile.attestMigration("valid", "Verified: " + words)
                    dialog.close(); dialog.done()
                }
                contentItem: Text {
                    textFormat: Text.PlainText; text: vouchButton.text; color: vouchButton.enabled ? Skin.onAccent : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0
                    color: vouchButton.enabled ? Skin.accent : Skin.surfaceRaised
                    border.width: vouchButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
