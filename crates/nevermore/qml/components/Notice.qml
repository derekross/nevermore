import QtQuick
import app.nevermore

// A short message after an action ("Posted to 4 relays"). Fades out.
Rectangle {
    id: notice
    readonly property string message: Actions.notice
    visible: opacity > 0
    opacity: message.length > 0 ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: 180 } }
    width: Math.min(label.implicitWidth + 36, parent ? parent.width - 48 : 600)
    height: label.implicitHeight + 20
    radius: Skin.pill > 0 ? height / 2 : Skin.radius / 2
    color: Skin.surfaceRaised
    border.width: 1
    border.color: Skin.line
    Accessible.role: Accessible.AlertMessage
    Accessible.name: message

    Text {
        id: label
        anchors.centerIn: parent
        width: Math.min(implicitWidth, notice.width - 36)
        text: notice.message
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Skin.text
        font.family: Skin.bodyFont
        font.pixelSize: 14
    }
    Timer { running: notice.message.length > 0; interval: 4000; onTriggered: Actions.clearNotice() }
}
