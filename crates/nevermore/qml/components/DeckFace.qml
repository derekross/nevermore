import QtQuick
import app.nevermore

// What stands for a deck (an entry of Decks.decksJson): its line icon, its
// emoji, or its initials.
Item {
    id: face
    property var deck: null
    property color color: Skin.text
    property int size: 18
    property bool bold: false
    /// Whether to draw initials when it has no icon (not beside its name).
    property bool initials: true
    readonly property string path: deck ? deck.path : ""
    readonly property string text: !deck ? "" : deck.emoji.length > 0 ? deck.emoji : initials ? deck.initials : ""
    visible: path.length > 0 || text.length > 0
    implicitWidth: path.length > 0 ? size : label.implicitWidth
    implicitHeight: size

    Icon { anchors.centerIn: parent; visible: face.path.length > 0; path: face.path; size: face.size; color: face.color }
    Text {
        id: label
        anchors.centerIn: parent
        visible: face.path.length === 0
        textFormat: Text.PlainText
        text: face.text
        color: face.color
        font.family: Skin.bodyFont
        font.pixelSize: face.deck && face.deck.emoji.length > 0 ? face.size : Math.round(face.size * 0.72)
        font.weight: face.bold ? Font.DemiBold : Font.Normal
    }
}
