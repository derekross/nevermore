import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A deck column: a titled, independently scrolling feed.
FocusScope {
    id: column
    property string title: ""
    property string subtitle: ""
    property bool active: false
    property alias model: list.model
    property alias currentIndex: list.currentIndex

    signal replyRequested(var note)
    // The selected note, for keyboard actions: { id, author, content } or null.
    function currentNote() {
        const item = list.currentItem
        return item && item.eventId.length > 0 ? { id: item.eventId, author: item.author, content: item.content } : null
    }
    function next() { list.incrementCurrentIndex() }
    function previous() { list.decrementCurrentIndex() }

    implicitWidth: 380

    Rectangle {
        id: frame
        anchors.fill: parent
        color: Skin.chrome === "rail" ? "transparent" : Skin.surface
        radius: Skin.chrome === "floatingRail" ? Skin.radius : 0
        border.width: Skin.chrome === "rail" ? 0 : Skin.borderWidth
        border.color: column.active ? Skin.lineActive : Skin.line
        clip: true

        // Gothic: hairline divider instead of a frame.
        Rectangle {
            visible: Skin.chrome === "rail"
            anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
            width: 1
            color: Skin.line
        }

        Column {
            id: header
            anchors { left: parent.left; right: parent.right; top: parent.top }
            topPadding: Skin.chrome === "workspaceBar" ? 10 : 20
            bottomPadding: Skin.chrome === "workspaceBar" ? 10 : 12
            leftPadding: 20
            rightPadding: 20
            spacing: 2
            Text {
                width: parent.width - 40
                text: Skin.chrome === "workspaceBar" ? column.title.toLowerCase() : column.title
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.titleSize
                font.weight: Skin.titleWeight
                elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            Text {
                width: parent.width - 40
                visible: text.length > 0
                text: column.model && column.model.status && column.model.status.length > 0 ? column.model.status : column.subtitle
                color: Skin.textMuted
                font.family: Skin.chrome === "workspaceBar" ? Skin.monoFont : Skin.bodyFont
                font.pixelSize: Skin.chrome === "workspaceBar" ? 11 : 13
                font.italic: Skin.chrome === "rail"
                elide: Text.ElideRight
            }
        }
        Rectangle {
            anchors { left: parent.left; right: parent.right; top: header.bottom }
            height: 1
            color: Skin.line
            visible: Skin.chrome !== "floatingRail"
        }

        ListView {
            id: list
            anchors { left: parent.left; right: parent.right; top: header.bottom; bottom: parent.bottom
                      topMargin: 1; leftMargin: frame.border.width; rightMargin: frame.border.width; bottomMargin: frame.border.width }
            clip: true
            reuseItems: true
            focus: true
            keyNavigationEnabled: false
            highlightMoveDuration: 120
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            delegate: NoteCard {
                required property var model
                author: model.author
                content: model.content
                age: model.age
                action: model.action
                eventId: model.eventId
                onReplyRequested: column.replyRequested({ id: eventId, author: author, content: content })
                width: ListView.view.width
                current: column.active && ListView.isCurrentItem
            }
        }
    }
}
