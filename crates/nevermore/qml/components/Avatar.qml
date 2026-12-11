import QtQuick
import app.nevermore

// A profile picture, or the name's initial. Pictures load only when allowed
// (people you follow, or "load media from everyone"); loading tells the
// picture's server your IP.
Rectangle {
    id: avatar
    property string url: ""
    property string name: ""
    property bool allowed: false
    property int size: 40
    width: size
    height: size
    radius: Skin.avatarRound ? size / 2 : Math.max(2, Skin.radius / 6)
    color: Skin.surfaceRaised
    clip: true
    Accessible.ignored: true

    Text {
        anchors.centerIn: parent
        visible: img.status !== Image.Ready
        text: (avatar.name || "?").charAt(0).toUpperCase()
        color: Skin.textMuted
        font.family: Skin.displayFont
        font.pixelSize: avatar.size * 0.45
    }
    Image {
        id: img
        anchors.fill: parent
        source: avatar.allowed && avatar.url.length > 0 ? avatar.url : ""
        sourceSize.width: avatar.size * 2
        sourceSize.height: avatar.size * 2
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        cache: true
        smooth: true
    }
}
