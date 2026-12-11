import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// The assistant: ask about your network; it reads through Nevermore's
// tools and may propose actions, which wait here for your approval.
Item {
    id: view
    property string initial: ""
    signal linkActivated(string link)

    Assistant {
        id: assistant
        Component.onCompleted: if (view.initial.length > 0) ask(view.initial)
    }
    readonly property var chat: JSON.parse(assistant.chatJson || "[]")
    readonly property var proposals: JSON.parse(assistant.proposalsJson || "[]")

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Approval tray: nothing is signed until you say so.
        Rectangle {
            visible: view.proposals.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(trayCol.implicitHeight + 20, view.height * 0.55)
            color: Qt.alpha(Skin.accent, 0.10)
            border.width: 1
            border.color: Skin.accent
            Flickable {
                anchors.fill: parent
                anchors.margins: 10
                clip: true
                contentHeight: trayCol.implicitHeight
                ColumnLayout {
                    id: trayCol
                    width: parent.width
                    spacing: 8
                    Text {
                        textFormat: Text.PlainText
                        text: view.proposals.length === 1 ? "Waiting for your approval" : view.proposals.length + " waiting for your approval"
                        color: Skin.accent
                        font.family: Skin.bodyFont
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                    }
                    Repeater {
                        model: view.proposals
                        Rectangle {
                            id: prop
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: pcol.implicitHeight + 20
                            color: Skin.surface
                            radius: Skin.pill > 0 ? 12 : 2
                            border.width: 1
                            border.color: Skin.line
                            ColumnLayout {
                                id: pcol
                                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
                                spacing: 4
                                Text { textFormat: Text.PlainText; text: prop.modelData.title; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold }
                                Text {
                                    Layout.fillWidth: true
                                    visible: prop.modelData.to_text.length > 0
                                    text: "To " + prop.modelData.to_text
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight
                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                                }
                                // Exactly what would be posted.
                                Rectangle {
                                    Layout.fillWidth: true
                                    implicitHeight: detailText.implicitHeight + 12
                                    color: Skin.inset
                                    radius: 4
                                    Text {
                                        id: detailText
                                        x: 6; y: 6; width: parent.width - 12
                                        text: prop.modelData.detail
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        color: Skin.text
                                        font.family: Skin.bodyFont
                                        font.pixelSize: Skin.bodySize - 1
                                    }
                                }
                                Text {
                                    Layout.fillWidth: true
                                    visible: prop.modelData.why.length > 0
                                    text: "Why: " + prop.modelData.why
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap
                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12; font.italic: true
                                }
                                RowLayout {
                                    spacing: 8
                                    Button {
                                        id: ok
                                        text: "Approve and sign"
                                        onClicked: assistant.approve(prop.modelData.id)
                                        contentItem: Text {
                                            textFormat: Text.PlainText; text: ok.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                        background: Rectangle { implicitHeight: 30; implicitWidth: 130; radius: Skin.pill > 0 ? 15 : 0; color: Skin.accent
                                            border.width: ok.visualFocus ? 2 : 0; border.color: Skin.link }
                                    }
                                    Button {
                                        id: no
                                        text: "Reject"
                                        onClicked: assistant.reject(prop.modelData.id)
                                        contentItem: Text {
                                            textFormat: Text.PlainText; text: no.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                        background: Rectangle { implicitHeight: 30; implicitWidth: 80; radius: Skin.pill > 0 ? 15 : 0; color: "transparent"
                                            border.width: no.visualFocus ? 2 : 1; border.color: no.visualFocus ? Skin.link : Skin.line }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 10
            topMargin: 12
            bottomMargin: 12
            model: view.chat
            ScrollBar.vertical: ScrollBar {}
            onCountChanged: Qt.callLater(() => list.positionViewAtEnd())
            header: Text {
                textFormat: Text.PlainText
                width: list.width
                visible: view.chat.length === 0
                height: visible ? implicitHeight + 16 : 0
                leftPadding: 16; rightPadding: 16
                wrapMode: Text.Wrap
                text: assistant.backend.length > 0
                      ? "Ask about your network: “What happened overnight?”, “Who's talking about relays?”, “Summarise this thread”. " + assistant.backend + " reads through Nevermore's tools; anything it proposes waits here for your approval."
                      : "No assistant is set up. Install Claude Code or OpenCode, then choose it in Settings."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
            delegate: Item {
                id: turn
                required property var modelData
                width: list.width
                height: bubble.height
                Rectangle {
                    id: bubble
                    readonly property bool mine: turn.modelData.role === "you"
                    x: mine ? list.width - width - 12 : 12
                    width: mine ? Math.min(list.width * 0.8, body.implicitWidth + 24) : list.width - 24
                    height: body.implicitHeight + 20
                    radius: Skin.pill > 0 ? 14 : 3
                    color: mine ? Qt.alpha(Skin.accent, 0.22) : (turn.modelData.role === "error" ? Skin.dangerSurface : Skin.surfaceRaised)
                    Text {
                        id: body
                        x: 12; y: 10
                        width: Math.min(implicitWidth, (bubble.mine ? list.width * 0.8 : list.width - 24) - 24)
                        textFormat: Text.RichText
                        text: turn.modelData.html.split("#010203").join(Skin.link.toString())
                        color: turn.modelData.role === "error" ? Skin.dangerText : Skin.text
                        wrapMode: Text.Wrap
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize - 1
                        lineHeight: 1.2
                        onLinkActivated: (link) => view.linkActivated(link)
                        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
                    }
                }
            }
            footer: Text {
                textFormat: Text.PlainText
                width: list.width
                visible: assistant.busy
                height: visible ? 30 : 0
                leftPadding: 16
                text: "Thinking…"
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
                font.italic: true
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 10
            spacing: 8
            TextField {
                id: box
                Layout.fillWidth: true
                placeholderText: "Ask the assistant…"
                placeholderTextColor: Skin.textMuted
                color: Skin.text
                font.family: Skin.bodyFont
                enabled: !assistant.busy
                onAccepted: { assistant.ask(text); text = "" }
                background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.pill > 0 ? 19 : 2
                    border.width: box.activeFocus ? 2 : 1; border.color: box.activeFocus ? Skin.link : Skin.line }
                Accessible.name: "Ask the assistant"
            }
            IconButton { iconPath: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"; label: "Clear the conversation"; onClicked: assistant.clear() }
        }
    }
}
