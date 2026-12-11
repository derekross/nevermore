import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// One menu entry. `danger` for destructive actions (delete, mute, report).
MenuItem {
    id: item
    property bool danger: false
    implicitHeight: visible ? 34 : 0
    leftPadding: item.checkable ? 32 : 12
    rightPadding: 12
    font.family: Skin.bodyFont
    font.pixelSize: 14
    contentItem: Text {
        textFormat: Text.PlainText
        text: item.text
        font: item.font
        color: !item.enabled ? Skin.textMuted : item.danger ? Skin.danger : Skin.text
        opacity: item.enabled ? 1 : 0.5
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
    }
    indicator: Text {
        textFormat: Text.PlainText
        visible: item.checkable && item.checked
        x: 12
        anchors.verticalCenter: parent.verticalCenter
        text: "✓"
        color: Skin.accent
        font.pixelSize: 14
    }
    arrow: Text {
        textFormat: Text.PlainText
        visible: item.subMenu !== null
        x: item.width - width - 10
        anchors.verticalCenter: parent.verticalCenter
        text: "›"
        color: Skin.textMuted
        font.pixelSize: 16
    }
    background: Rectangle {
        radius: Skin.chrome === "floatingRail" ? 9 : Math.max(2, Skin.radius / 4)
        color: item.highlighted ? (item.danger ? Skin.dangerSurface : Skin.surfaceRaised) : "transparent"
    }
}
