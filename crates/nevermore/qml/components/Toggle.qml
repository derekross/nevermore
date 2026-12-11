import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A small, quiet on/off switch with a label.
Switch {
    id: toggle
    padding: 0
    spacing: 8
    font.family: Skin.bodyFont
    font.pixelSize: 13
    indicator: Rectangle {
        x: toggle.leftPadding
        anchors.verticalCenter: parent.verticalCenter
        implicitWidth: 28
        implicitHeight: 16
        radius: 8
        color: toggle.checked ? Skin.accent : "transparent"
        border.width: toggle.visualFocus ? 2 : 1
        border.color: toggle.visualFocus ? Skin.link : (toggle.checked ? Skin.accent : Skin.line)
        Rectangle {
            width: 10; height: 10; radius: 5
            anchors.verticalCenter: parent.verticalCenter
            x: toggle.checked ? parent.width - width - 3 : 3
            color: toggle.checked ? Skin.onAccent : Skin.textMuted
            Behavior on x { NumberAnimation { duration: 120 } }
        }
    }
    contentItem: Text {
        textFormat: Text.PlainText
        leftPadding: toggle.indicator.implicitWidth + toggle.spacing
        text: toggle.text
        color: Skin.textMuted
        font: toggle.font
        verticalAlignment: Text.AlignVCenter
    }
}
