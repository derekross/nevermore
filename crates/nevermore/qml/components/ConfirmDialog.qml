import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// "Are you sure?" with an optional extra choice.
Popup {
    id: dialog
    property string title: ""
    property string message: ""
    property string confirmText: "Delete"
    property string cancelText: "Cancel"
    property bool danger: true
    /// Shown when not empty, e.g. "Also delete the shared copy".
    property string optionText: ""
    property bool optionChecked: false
    property var onConfirm: null

    function ask(t, m, confirm, option, cb) {
        title = t; message = m; confirmText = confirm; optionText = option || ""; optionChecked = optionText.length > 0
        onConfirm = cb; open()
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(460, parent.width - 48)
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
        spacing: 12
        Text {
            Layout.fillWidth: true
            text: dialog.title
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
            visible: text.length > 0
            text: dialog.message
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Toggle {
            visible: dialog.optionText.length > 0
            text: dialog.optionText
            checked: dialog.optionChecked
            onToggled: dialog.optionChecked = checked
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Item { Layout.fillWidth: true }
            Button {
                id: cancel
                text: dialog.cancelText
                onClicked: dialog.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancel.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 84; radius: Skin.pill > 0 ? 17 : 0; color: "transparent"
                    border.width: cancel.visualFocus ? 2 : 1; border.color: cancel.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: ok
                text: dialog.confirmText
                onClicked: { const cb = dialog.onConfirm; const opt = dialog.optionChecked; dialog.close(); if (cb) cb(opt) }
                contentItem: Text {
                    textFormat: Text.PlainText; text: ok.text; color: dialog.danger ? Skin.dangerText : Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 96; radius: Skin.pill > 0 ? 17 : 0
                    color: dialog.danger ? "transparent" : Skin.accent
                    border.width: ok.visualFocus ? 2 : 1; border.color: ok.visualFocus ? Skin.link : (dialog.danger ? Skin.danger : Skin.accent) }
            }
        }
    }
}
