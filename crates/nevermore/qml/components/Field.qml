import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A text input in the current skin.
TextField {
    id: field
    property bool mono: false
    implicitHeight: 36
    placeholderTextColor: Skin.textMuted
    color: Skin.text
    selectByMouse: true
    font.family: mono ? Skin.monoFont : Skin.bodyFont
    font.pixelSize: 13
    background: Rectangle {
        color: Skin.inset
        radius: Skin.radius / 3
        border.width: field.activeFocus ? 2 : 1
        border.color: field.activeFocus ? Skin.link : Skin.line
    }
    Accessible.name: placeholderText
}
