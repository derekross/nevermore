import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A small checkable choice.
Button {
    id: chip
    property int textSize: 12
    checkable: true
    padding: 0
    leftPadding: 12
    rightPadding: 12
    contentItem: Text {
        textFormat: Text.PlainText
        text: chip.text
        color: chip.checked ? Skin.onAccent : Skin.text
        font.family: Skin.bodyFont
        font.pixelSize: chip.textSize
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
    background: Rectangle {
        implicitHeight: 28
        radius: Skin.pill > 0 ? 14 : 0
        color: chip.checked ? Skin.accent : (chip.hovered ? Skin.surfaceRaised : "transparent")
        border.width: chip.visualFocus ? 2 : 1
        border.color: chip.visualFocus ? Skin.link : (chip.checked ? Skin.accent : Skin.line)
    }
    Accessible.checkable: true
    Accessible.checked: checked
}
