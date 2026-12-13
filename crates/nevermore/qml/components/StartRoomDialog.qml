import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Start an audio room you host, on Nests' servers.
Popup {
    id: dlg
    signal started(string address)
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.18)
    width: Math.min(520, parent.width - 48)
    modal: true
    focus: true
    padding: 20
    property string presetTitle: ""
    /// Open with a name already filled in (from the composer).
    function openWith(name) { presetTitle = name; open() }
    onOpened: { title.text = presetTitle; presetTitle = ""; summary.text = ""; title.forceActiveFocus() }
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle { color: Skin.surface; radius: Skin.radius; border.width: Skin.borderWidth; border.color: Skin.lineActive }

    Connections {
        target: Actions
        function onRoomStarted(address) { dlg.close(); dlg.started(address) }
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text { textFormat: Text.PlainText; text: "Start an audio room"; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: Skin.titleSize - 4; font.weight: Skin.titleWeight }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: "Live now, hosted by you on Nests' servers (moq.nostrnests.com). Anyone with the link can listen; you choose who speaks."
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
        }
        TextField {
            id: title
            Layout.fillWidth: true
            placeholderText: "What's it about?"
            placeholderTextColor: Skin.textMuted
            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
            background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.radius / 3
                border.width: title.activeFocus ? 2 : 1; border.color: title.activeFocus ? Skin.link : Skin.line }
            onAccepted: go.clicked()
            Accessible.name: "Room name"
        }
        TextField {
            id: summary
            Layout.fillWidth: true
            placeholderText: "A line about it (optional)"
            placeholderTextColor: Skin.textMuted
            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
            background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.radius / 3
                border.width: summary.activeFocus ? 2 : 1; border.color: summary.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Room description"
        }
        RowLayout {
            Layout.alignment: Qt.AlignRight
            spacing: 10
            Button {
                id: cancel
                text: "Cancel"
                onClicked: dlg.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancel.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancel.visualFocus ? 2 : 1; border.color: cancel.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: go
                text: Actions.busy ? "Starting…" : "Start room"
                enabled: title.text.trim().length > 0 && !Actions.busy
                onClicked: if (enabled) Actions.startRoom(title.text, summary.text)
                contentItem: Text {
                    textFormat: Text.PlainText; text: go.text; color: go.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 110; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0
                    color: go.enabled ? Skin.accent : Skin.surfaceRaised; border.width: go.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
