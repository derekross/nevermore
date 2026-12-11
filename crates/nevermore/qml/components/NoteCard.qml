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
    property string eventId: ""
    property string pubkey: ""
    property string html: ""
    property var images: []
    property bool autoload: false
    signal replyRequested()
    signal linkActivated(string link)
    property bool current: false

    implicitHeight: body.implicitHeight + (Skin.chrome === "floatingRail" ? 28 : 32)
    readonly property bool showActions: card.current || hover.hovered || card.activeFocus
    HoverHandler { id: hover }
    TapHandler {
        // Opens the thread; taps on links and buttons are handled by them first.
        onTapped: if (card.eventId.length > 0) card.linkActivated("thread:" + card.eventId)
    }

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
            // Author opens their profile.
            TapHandler { onTapped: if (card.pubkey.length > 0) card.linkActivated("profile:" + card.pubkey) }
            HoverHandler { cursorShape: card.pubkey.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
            elide: Text.ElideRight
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            // Built in Rust from escaped content: only <br> and links we made.
            textFormat: Text.StyledText
            text: card.html.length > 0 ? card.html : card.content
            linkColor: Skin.link
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize
            wrapMode: Text.Wrap
            lineHeight: 1.15
            onLinkActivated: (link) => card.linkActivated(link)
            HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
        }
        MediaStrip {
            Layout.fillWidth: true
            Layout.topMargin: 4
            images: card.images
            autoload: card.autoload
        }

    }

        // Reply, repost, like. Shown on hover or for the selected note
        // (always there for keyboard and screen-reader users via r / b / f).
    Row {
        anchors { top: parent.top; right: parent.right; topMargin: 6; rightMargin: 10 }
        visible: card.eventId.length > 0 && card.action === "" && card.showActions
        spacing: 2
        z: 2
            Repeater {
                model: [
                    { label: "Reply", key: "r", path: "M9 14L4 9l5-5M4 9h11a5 5 0 015 5v6" },
                    { label: "Repost", key: "b", path: "M17 2l4 4-4 4M3 12V10a4 4 0 014-4h14M7 22l-4-4 4-4M21 12v2a4 4 0 01-4 4H3" },
                    { label: "Like", key: "f", path: "M12 21l-8-8a5 5 0 017-7l1 1 1-1a5 5 0 017 7z" }
                ]
                IconButton {
                    required property var modelData
                    implicitWidth: 36
                    implicitHeight: 32
                    iconPath: modelData.path
                    label: modelData.label + " (" + modelData.key + ")"
                    onClicked: {
                        if (modelData.label === "Reply") card.replyRequested()
                        else if (modelData.label === "Repost") Actions.repost(card.eventId)
                        else Actions.like(card.eventId)
                    }
                }
            }
        }
}
