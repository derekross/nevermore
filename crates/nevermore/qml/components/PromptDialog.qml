import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Ask for one line of text (e.g. a deck name).
Popup {
    id: dialog
    property string title: ""
    property string confirmText: "Save"
    property var onAccept: null
    function ask(t, initial, confirm, cb) { title = t; field.text = initial || ""; confirmText = confirm || "Save"; onAccept = cb; open(); field.forceActiveFocus(); field.selectAll() }
    function accept() { const v = field.text.trim(); if (v.length === 0) return; const cb = onAccept; close(); if (cb) cb(v) }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(420, parent.width - 48)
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
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Field { id: field; Layout.fillWidth: true; placeholderText: dialog.title; onAccepted: dialog.accept() }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            Button {
                id: ok
                text: dialog.confirmText
                onClicked: dialog.accept()
                contentItem: Text {
                    textFormat: Text.PlainText; text: ok.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 96; radius: Skin.pill > 0 ? 17 : 0; color: Skin.accent
                    border.width: ok.visualFocus ? 2 : 1; border.color: ok.visualFocus ? Skin.link : Skin.accent }
            }
        }
    }
}
