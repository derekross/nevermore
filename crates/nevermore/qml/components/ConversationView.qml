import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// One conversation: messages oldest to newest, and a box to write.
Item {
    id: view
    property string conversation: ""
    signal linkActivated(string link)
    readonly property alias title: messages.title

    Messages {
        id: messages
        Component.onCompleted: { open(view.conversation); sync() }
        onSent: box.text = ""
    }
    readonly property var list: JSON.parse(messages.messagesJson || "[]")

    function time(t) {
        const d = new Date(t * 1000)
        const today = new Date().toDateString() === d.toDateString()
        return today ? d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat) : d.toLocaleString(Qt.locale(), Locale.ShortFormat)
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            visible: messages.request
            Layout.fillWidth: true
            Layout.preferredHeight: reqText.implicitHeight + 20
            color: Skin.inset
            Text {
                id: reqText
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
                wrapMode: Text.Wrap
                text: "Message request: they're outside your network. Links don't open by themselves. Replying moves this to your inbox."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
        }

        ListView {
            id: thread
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 6
            topMargin: 12
            bottomMargin: 12
            model: view.list
            ScrollBar.vertical: ScrollBar {}
            onCountChanged: Qt.callLater(() => thread.positionViewAtEnd())
            delegate: Item {
                id: msg
                required property var modelData
                required property int index
                readonly property bool mine: modelData.mine
                readonly property bool sameAsPrev: index > 0 && view.list[index - 1].sender === modelData.sender
                width: thread.width
                height: bubble.height + (nameLine.visible ? nameLine.height + 2 : 0)
                Text {
                    id: nameLine
                    visible: !msg.mine && !msg.sameAsPrev && view.title.indexOf(",") >= 0
                    x: 14
                    text: msg.modelData.name
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 11
                }
                Rectangle {
                    id: bubble
                    y: nameLine.visible ? nameLine.height + 2 : 0
                    readonly property int maxW: Math.round(thread.width * 0.78)
                    width: Math.min(maxW, Math.max(body.implicitWidth, stamp.implicitWidth) + 24)
                    height: body.implicitHeight + stamp.implicitHeight + 18
                    x: msg.mine ? thread.width - width - 12 : 12
                    radius: Skin.pill > 0 ? 14 : Math.max(2, Skin.radius / 3)
                    color: msg.mine ? Qt.rgba(Skin.accent.r, Skin.accent.g, Skin.accent.b, 0.28) : Skin.surfaceRaised
                    border.width: Skin.borderWidth > 1 ? 1 : 0
                    border.color: Skin.line
                    Text {
                        id: body
                        x: 12; y: 8
                        width: Math.min(implicitWidth, bubble.maxW - 24)
                        textFormat: Text.RichText
                        text: msg.modelData.file_url.length > 0
                              ? "📎 <a href=\"" + msg.modelData.file_url + "\" style=\"color:#010203;text-decoration:none\">" + (msg.modelData.file_type || "file") + "</a>"
                              : msg.modelData.html
                        Component.onCompleted: text = text.split("#010203").join(Skin.link.toString())
                        color: Skin.text
                        wrapMode: Text.Wrap
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize - 1
                        onLinkActivated: (link) => view.linkActivated(link)
                        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
                    }
                    Text {
                        id: stamp
                        anchors { right: parent.right; bottom: parent.bottom; rightMargin: 10; bottomMargin: 5 }
                        text: view.time(msg.modelData.at)
                        color: Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: 10
                    }
                }
            }
        }

        Text {
            visible: messages.error.length > 0
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 14
            wrapMode: Text.Wrap
            text: messages.error
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 10
            spacing: 8
            ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(120, Math.max(38, box.implicitHeight))
                TextArea {
                    id: box
                    placeholderText: "Write a message (Enter sends, Shift+Enter for a new line)"
                    placeholderTextColor: Skin.textMuted
                    color: Skin.text
                    wrapMode: TextArea.Wrap
                    font.family: Skin.bodyFont
                    font.pixelSize: Skin.bodySize - 1
                    enabled: !messages.sending
                    background: Rectangle { color: Skin.inset; radius: Skin.pill > 0 ? 18 : Skin.radius / 3
                        border.width: box.activeFocus ? 2 : 1; border.color: box.activeFocus ? Skin.link : Skin.line }
                    Keys.onReturnPressed: (e) => {
                        if (e.modifiers & Qt.ShiftModifier) { e.accepted = false; return }
                        messages.send(box.text)
                    }
                    Accessible.name: "Message"
                }
            }
            Button {
                id: sendButton
                text: messages.sending ? "Sending…" : "Send"
                enabled: box.text.trim().length > 0 && !messages.sending
                onClicked: messages.send(box.text)
                contentItem: Text { text: sendButton.text; color: sendButton.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 38; implicitWidth: 80; radius: Skin.pill > 0 ? 19 : 0
                    color: sendButton.enabled ? Skin.accent : "transparent"; border.width: 1; border.color: sendButton.enabled ? Skin.accent : Skin.line }
            }
        }
    }
}
