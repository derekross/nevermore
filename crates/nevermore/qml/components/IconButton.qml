import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A 44px icon-only button. `label` is read by screen readers and shown as a tooltip.
AbstractButton {
    id: btn
    property string iconPath: ""
    property string label: ""
    property bool selected: false
    property bool primary: false

    implicitWidth: 44
    implicitHeight: 44
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.name: label
    ToolTip.visible: hovered && label.length > 0
    ToolTip.text: label
    ToolTip.delay: 600

    background: Rectangle {
        radius: Skin.avatarRound ? width / 2 : Skin.radius / 2
        color: btn.primary ? Skin.accent
             : btn.selected ? Skin.surfaceRaised
             : btn.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
        border.width: btn.visualFocus ? 2 : 0
        border.color: Skin.link
    }
    contentItem: Item {
        Icon {
            anchors.centerIn: parent
            path: btn.iconPath
            color: btn.primary ? Skin.onAccent : (btn.selected || btn.hovered ? Skin.text : Skin.textMuted)
        }
    }
}
