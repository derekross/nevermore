import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A note footer button: an icon (or emoji) and a count. `active` marks what
// you did yourself (your reaction, your repost).
AbstractButton {
    id: btn
    property string iconPath: ""
    /// Shown instead of the icon (e.g. your reaction, or the top reactions).
    property string emoji: ""
    property string label: ""
    property real count: 0
    property bool active: false
    property color activeColor: Skin.accent

    /// 1234 → "1.2k", 0 → "".
    function compactCount(n) {
        if (n <= 0) return ""
        if (n < 1000) return String(Math.round(n))
        if (n < 1e6) return (n < 1e4 ? (n / 1e3).toFixed(1).replace(/\.0$/, "") : Math.round(n / 1e3)) + "k"
        return (n < 1e7 ? (n / 1e6).toFixed(1).replace(/\.0$/, "") : Math.round(n / 1e6)) + "M"
    }

    implicitHeight: 30
    implicitWidth: row.implicitWidth + 16
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.name: label + (count > 0 ? ", " + Math.round(count) : "")
    ToolTip.visible: hovered && label.length > 0
    ToolTip.text: label
    ToolTip.delay: 600

    background: Rectangle {
        radius: height / 2
        color: btn.hovered ? Qt.alpha(Skin.surfaceRaised, 0.7) : "transparent"
        border.width: btn.visualFocus ? 2 : 0
        border.color: Skin.link
    }
    contentItem: Item {
        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: 5
            Icon {
                visible: btn.emoji.length === 0
                path: btn.iconPath
                size: 16
                color: btn.active ? btn.activeColor : (btn.hovered ? Skin.text : Skin.textMuted)
                strokeWidth: btn.active ? 2.2 : 1.6
            }
            Text {
                visible: btn.emoji.length > 0
                textFormat: Text.PlainText
                text: btn.emoji
                font.pixelSize: 14
            }
            Text {
                visible: text.length > 0
                textFormat: Text.PlainText
                text: btn.compactCount(btn.count)
                color: btn.active ? btn.activeColor : Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
                font.weight: btn.active ? Font.DemiBold : Font.Normal
            }
        }
    }
}
