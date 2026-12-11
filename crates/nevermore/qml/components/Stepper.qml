import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A compact number field with small − / + buttons, in the skin's colors.
SpinBox {
    id: box
    implicitHeight: 28
    implicitWidth: Math.max(88, field.implicitWidth + 2 * 24 + 8)
    leftPadding: 24
    rightPadding: 24
    font.family: Skin.bodyFont
    font.pixelSize: 13

    contentItem: TextInput {
        id: field
        z: 2
        text: box.displayText
        font: box.font
        color: Skin.text
        selectionColor: Skin.accent
        selectedTextColor: Skin.onAccent
        horizontalAlignment: Qt.AlignHCenter
        verticalAlignment: Qt.AlignVCenter
        readOnly: !box.editable
        validator: box.validator
        inputMethodHints: Qt.ImhFormattedNumbersOnly
    }
    component Step: Rectangle {
        property bool pressed: false
        property bool hovered: false
        property string glyph: ""
        implicitWidth: 22
        implicitHeight: 22
        radius: Skin.pill > 0 ? 11 : 2
        color: pressed ? Skin.lineActive : hovered ? Skin.surfaceRaised : "transparent"
        Text { textFormat: Text.PlainText; anchors.centerIn: parent; text: parent.glyph; color: Skin.textMuted; font.pixelSize: 14; font.family: Skin.bodyFont }
    }
    down.indicator: Step {
        x: 3
        y: (box.height - height) / 2
        glyph: "−"
        pressed: box.down.pressed
        hovered: box.down.hovered
    }
    up.indicator: Step {
        x: box.width - width - 3
        y: (box.height - height) / 2
        glyph: "+"
        pressed: box.up.pressed
        hovered: box.up.hovered
    }
    background: Rectangle {
        color: Skin.inset
        radius: Skin.pill > 0 ? 14 : Skin.radius / 3
        border.width: box.visualFocus || field.activeFocus ? 2 : 1
        border.color: box.visualFocus || field.activeFocus ? Skin.link : Skin.line
    }
}
