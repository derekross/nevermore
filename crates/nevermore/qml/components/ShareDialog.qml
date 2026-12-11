import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// After sharing a column: its address, to copy and send to people.
Popup {
    id: dialog
    property string naddr: ""
    function show(link) { naddr = link; open() }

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
        spacing: 12
        Text {
            textFormat: Text.PlainText
            text: "Column shared"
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
            text: "Anyone can add it in Nevermore with Add column › Import. Sharing again later updates this same address."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Field {
            Layout.fillWidth: true
            mono: true
            readOnly: true
            text: dialog.naddr
            Accessible.name: "Column address"
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            Button {
                id: copy
                text: "Copy address"
                onClicked: { dialog.contentItem.Window.window.copyText("nostr:" + dialog.naddr); dialog.close() }
                contentItem: Text {
                    textFormat: Text.PlainText; text: copy.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 34; implicitWidth: 120; radius: Skin.pill > 0 ? 17 : 0; color: Skin.accent
                    border.width: copy.visualFocus ? 2 : 1; border.color: copy.visualFocus ? Skin.link : Skin.accent }
            }
        }
    }
}
