import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Report a person (and optionally a note), NIP-56. Reports are public.
Popup {
    id: dialog
    property string pubkey: ""
    property string eventId: ""
    property string personName: ""
    property string kind: "spam"

    function openFor(pk, id, name) { pubkey = pk; eventId = id || ""; personName = name || "this person"; kind = "spam"; reason.text = ""; open() }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(520, parent.width - 48)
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

    contentItem: ColumnLayout {
        spacing: 10
        Text {
            Layout.fillWidth: true
            text: dialog.eventId.length > 0 ? "Report this note" : "Report " + dialog.personName
            textFormat: Text.PlainText
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: "Reports are public and signed by you. People who follow you can use them to filter. To just stop seeing someone, mute them instead."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Repeater {
            model: [
                { k: "spam", label: "Spam" },
                { k: "impersonation", label: "Impersonating someone" },
                { k: "illegal", label: "Illegal content" },
                { k: "nudity", label: "Nudity" },
                { k: "malware", label: "Malware or scams" },
                { k: "profanity", label: "Hateful or abusive" },
                { k: "other", label: "Something else" }
            ]
            RadioButton {
                id: choice
                required property var modelData
                text: modelData.label
                checked: dialog.kind === modelData.k
                onToggled: dialog.kind = modelData.k
                contentItem: Text {
                    textFormat: Text.PlainText; leftPadding: choice.indicator.width + 8; text: choice.text; color: Skin.text
                    font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1; verticalAlignment: Text.AlignVCenter }
            }
        }
        TextField {
            id: reason
            Layout.fillWidth: true
            placeholderText: "Details (optional)"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 14
            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                border.width: reason.activeFocus ? 2 : 1; border.color: reason.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Details"
        }
        RowLayout {
            Item { Layout.fillWidth: true }
            Button {
                id: cancelReport
                text: "Cancel"
                onClicked: dialog.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelReport.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancelReport.visualFocus ? 2 : 1; border.color: cancelReport.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: sendReport
                text: "Report"
                onClicked: { Actions.report(dialog.pubkey, dialog.eventId, dialog.kind, reason.text); dialog.close() }
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendReport.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 14
                    font.weight: Font.DemiBold; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: Skin.danger
                    border.width: sendReport.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
