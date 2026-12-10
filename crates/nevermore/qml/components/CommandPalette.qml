import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Ctrl+K: commands, and anything else goes to the assistant (wired up in M3).
Popup {
    id: palette
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.18)
    width: Math.min(640, parent.width - 48)
    modal: true
    focus: true
    padding: 0
    onOpened: input.forceActiveFocus()
    onClosed: input.text = ""

    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 0
        TextField {
            id: input
            Layout.fillWidth: true
            Layout.preferredHeight: 56
            leftPadding: 20
            placeholderText: "Ask for a feed, or type a command"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 16
            background: Item {}
            Accessible.name: "Command or request"
            Keys.onEscapePressed: palette.close()
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        Repeater {
            model: [
                "Make me a feed of Rust developers talking about relays",
                "Build a morning dashboard",
                "Switch skin  (Ctrl+Shift+S)"
            ]
            ItemDelegate {
                required property string modelData
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                leftPadding: 20
                text: modelData
                onClicked: { if (modelData.startsWith("Switch skin")) Skin.cycle(); palette.close() }
                contentItem: Text { text: parent.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 14
                    verticalAlignment: Text.AlignVCenter }
                background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
            }
        }
        Item { Layout.preferredHeight: 8 }
    }
}
