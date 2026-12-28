import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A sensitive change (profile, follow list, relays…) waiting to be signed:
// what it changes, in plain words. Nothing goes to the signer until you
// press Sign; Escape or Cancel drops it.
Popup {
    id: dialog
    readonly property var lines: { try { return JSON.parse(SignConfirm.lines) } catch (e) { return [] } }
    visible: SignConfirm.pending
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(520, parent.width - 48)
    modal: true
    focus: true
    padding: 20
    closePolicy: Popup.CloseOnEscape
    onClosed: if (SignConfirm.pending) SignConfirm.answer(false)
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            Layout.fillWidth: true
            // "Your profile" is a thing to change; a question is asked as it is.
            text: SignConfirm.title.endsWith("?") ? SignConfirm.title
                : "Change " + SignConfirm.title.charAt(0).toLowerCase() + SignConfirm.title.slice(1) + "?"
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            Layout.fillWidth: true
            text: SignConfirm.title.endsWith("?") ? "Check what this does before it goes to your signer. Everyone can see it."
                : "Check what this changes before it goes to your signer. Everyone can see the result."
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }
        ListView {
            id: changes
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 300)
            clip: true
            model: dialog.lines
            spacing: 4
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { visible: changes.contentHeight > changes.height + 1 }
            delegate: Text {
                required property string modelData
                width: ListView.view.width - 12
                text: "•  " + modelData
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: /^(Unfollow|Remove|Unmute)|removed|→/.test(modelData) ? Skin.dangerText : Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Item { Layout.fillWidth: true }
            Button {
                id: cancel
                text: "Cancel"
                onClicked: SignConfirm.answer(false)
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancel.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 84; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                    border.width: cancel.visualFocus ? 2 : 1; border.color: cancel.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: ok
                text: "Sign"
                onClicked: SignConfirm.answer(true)
                contentItem: Text {
                    textFormat: Text.PlainText; text: ok.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 96; radius: Skin.pill > 0 ? 17 : 0
                    color: Skin.accent
                    border.width: ok.visualFocus ? 2 : 1; border.color: ok.visualFocus ? Skin.link : Skin.accent }
            }
        }
    }
}
