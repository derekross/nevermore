import QtQuick
import QtQuick.Layouts
import app.nevermore

// One kind-1 note in a column.
Item {
    id: card
    property string author: ""
    property string content: ""
    property string age: ""
    property string action: ""
    property bool current: false

    implicitHeight: body.implicitHeight + (Skin.chrome === "floatingRail" ? 28 : 32)

    Rectangle {
        anchors.fill: parent
        anchors.margins: Skin.chrome === "floatingRail" ? 6 : 0
        radius: Skin.chrome === "floatingRail" ? 16 : 0
        color: card.current ? Skin.surfaceRaised
             : Skin.chrome === "floatingRail" ? Qt.rgba(1, 1, 1, 0.05) : "transparent"
    }
    Rectangle {
        visible: Skin.chrome !== "floatingRail"
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 16; rightMargin: 16 }
        height: 1
        color: Skin.line
        opacity: 0.7
    }

    ColumnLayout {
        id: body
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16; topMargin: 16 }
        spacing: 6

        Text {
            Layout.fillWidth: true
            textFormat: Text.PlainText
            text: card.author + (card.action.length > 0 ? " " + card.action : "") + "  ·  " + card.age
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
            elide: Text.ElideRight
        }
        Text {
            Layout.fillWidth: true
            visible: card.content.length > 0
            // Untrusted content: always plain text, never rich text or HTML.
            textFormat: Text.PlainText
            text: card.content
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize
            wrapMode: Text.Wrap
            lineHeight: 1.15
        }
    }
}
