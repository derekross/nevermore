import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Your conversations. Requests (people outside your network you haven't
// answered) are kept apart.
Item {
    id: view
    signal openConversation(string id)
    property bool requests: false

    Messages { id: messages; Component.onCompleted: sync() }
    readonly property var all: JSON.parse(messages.conversationsJson || "[]")
    readonly property var shown: all.filter(c => c.request === view.requests)

    function ago(t) {
        const s = Math.max(0, Date.now() / 1000 - t)
        if (s < 60) return "now"
        if (s < 3600) return Math.floor(s / 60) + "m"
        if (s < 86400) return Math.floor(s / 3600) + "h"
        if (s < 86400 * 7) return Math.floor(s / 86400) + "d"
        return new Date(t * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 14
            spacing: 8
            Repeater {
                model: [ { label: "Inbox", req: false }, { label: "Requests", req: true } ]
                Button {
                    id: seg
                    required property var modelData
                    readonly property bool on: view.requests === modelData.req
                    text: modelData.label + (modelData.req && messages.requestCount > 0 ? "  " + messages.requestCount : "")
                    onClicked: view.requests = modelData.req
                    contentItem: Text {
                        textFormat: Text.PlainText; text: seg.text; color: seg.on ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitHeight: 32; implicitWidth: 96; radius: Skin.pill > 0 ? 16 : 0
                        color: seg.on ? Skin.accent : "transparent"; border.width: 1; border.color: seg.on ? Skin.accent : Skin.line }
                }
            }
            Item { Layout.fillWidth: true }
            Text {
                textFormat: Text.PlainText
                visible: messages.syncing || messages.progress.length > 0
                text: messages.progress.length > 0 ? messages.progress : "Checking…"
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            Layout.bottomMargin: 8
            visible: view.requests
            wrapMode: Text.Wrap
            text: "From people outside your network whom you haven't answered. Their pictures don't load and they don't notify you. Replying moves them to your inbox."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.margins: 16
            visible: view.shown.length === 0 && !messages.syncing
            wrapMode: Text.Wrap
            text: view.requests ? "No message requests." : "No messages yet. Open someone's profile and choose Message to start one."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: view.shown
            ScrollBar.vertical: ScrollBar {}
            delegate: Rectangle {
                id: row
                required property var modelData
                width: list.width
                height: 68
                color: hover.hovered ? Skin.surfaceRaised : "transparent"
                HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: view.openConversation(row.modelData.id) }
                Accessible.role: Accessible.Button
                Accessible.name: modelData.title + (modelData.unread ? " (unread)" : "") + ": " + modelData.last_text
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 12
                    Avatar {
                        size: 40
                        readonly property var p: row.modelData.people.length > 0 ? row.modelData.people[0] : ({})
                        url: p.picture || ""
                        shape: p.shape || ""
                        name: row.modelData.title
                        // Requests never load pictures.
                        allowed: !row.modelData.request
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        RowLayout {
                            Layout.fillWidth: true
                            Text { Layout.fillWidth: true; text: row.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight
                                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize; font.weight: Font.DemiBold }
                            Text { textFormat: Text.PlainText; text: view.ago(row.modelData.last_at); color: row.modelData.unread ? Skin.accent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Text { Layout.fillWidth: true; text: (row.modelData.last_mine ? "You: " : "") + row.modelData.last_text
                                textFormat: Text.PlainText; elide: Text.ElideRight; maximumLineCount: 1
                                color: row.modelData.unread ? Skin.text : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 2 }
                            Rectangle { visible: row.modelData.unread === true; width: 8; height: 8; radius: 4; color: Skin.accent }
                        }
                    }
                }
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Skin.line; opacity: 0.6 }
            }
        }
    }
}
