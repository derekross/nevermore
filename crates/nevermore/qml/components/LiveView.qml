import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A live stream: the video (HLS), who's hosting, chat and zaps. Audio rooms
// (Nests): the stage, the audience, and joining to listen or speak.
Item {
    id: view
    property string spec: ""
    /// Theatre: the stage (video, or a room's speakers) wide on the left,
    /// the chat beside it. Only rearranges: the video keeps playing.
    property bool wide: false
    signal linkActivated(string link)

    Live { id: live; Component.onCompleted: load(view.spec); onSent: chatBox.text = "" }
    readonly property var chat: JSON.parse(live.chatJson || "[]")

    Text {
        textFormat: Text.PlainText
        anchors.centerIn: parent
        visible: live.state !== "ready"
        text: live.state === "missing" ? "Couldn't find this stream." : "Loading the stream…"
        color: Skin.textMuted
        font.family: Skin.bodyFont
    }

    GridLayout {
        anchors.fill: parent
        visible: live.state === "ready"
        columns: view.wide ? 2 : 1
        rowSpacing: 0
        columnSpacing: 0

      ColumnLayout {
        id: stagePane
        Layout.fillWidth: true
        Layout.fillHeight: view.wide
        Layout.alignment: Qt.AlignTop
        spacing: 0

        // The video: from people you follow it starts by itself; others wait
        // for a click (loading it shows the stream's server your IP).
        VideoPlayer {
            visible: !live.room && live.streamUrl.length > 0 && live.status !== "ended"
            Layout.fillWidth: true
            // Theatre: as tall as the pane allows (letterboxed); else 16:9.
            Layout.fillHeight: view.wide
            Layout.preferredHeight: view.wide ? -1 : Math.round(width * 9 / 16)
            url: live.streamUrl
            trusted: live.trusted
            radius: 0
            // Opening a stream is asking to watch it: it takes the one
            // playing slot (from people you follow; others still need a click).
            claim: true
            preferMpv: true
        }
        // A room's cover image (from people you follow, or with strangers'
        // media allowed).
        Image {
            id: roomCover
            visible: live.room && live.image.length > 0 && (live.trusted || MediaPrefs.strangerMedia) && status === Image.Ready
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? Math.min(220, Math.round(width * 9 / 21)) : 0
            source: live.room && (live.trusted || MediaPrefs.strangerMedia) ? live.image : ""
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            clip: true
        }
        NestPanel {
            visible: live.room
            Layout.fillWidth: true
            address: view.spec.replace(/^live:/, "")
            trusted: live.trusted
            onLinkActivated: (l) => view.linkActivated(l)
        }
        Rectangle {
            visible: !live.room && (live.status === "ended" || live.streamUrl.length === 0)
            Layout.fillWidth: true
            Layout.preferredHeight: 120
            color: Skin.inset
            Text {
                textFormat: Text.PlainText
                anchors.centerIn: parent
                width: parent.width - 32
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: live.status === "ended" ? "This stream has ended." : "No video link in this stream."
                color: Skin.textMuted
                font.family: Skin.bodyFont
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 14
            spacing: 4
            Text {
                Layout.fillWidth: true
                text: live.title.length > 0 ? live.title : "Untitled stream"
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.bodySize + 4
                font.weight: Skin.titleWeight
            }
            RowLayout {
                spacing: 8
                Text {
                    textFormat: Text.PlainText
                    text: (live.status === "live" ? "🔴 Live" : live.status === "ended" ? "Ended" : "Planned")
                    color: live.status === "live" ? Skin.dangerText : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 12
                }
                Text {
                    textFormat: Text.PlainText
                    text: live.host
                    color: Skin.link
                    font.family: Skin.bodyFont; font.pixelSize: 12
                    TapHandler { onTapped: view.linkActivated("profile:" + live.hostPubkey) }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                // Published by a stranger who names someone else as host.
                Text {
                    visible: live.publishedBy.length > 0
                    textFormat: Text.PlainText
                    text: "unconfirmed · published by " + live.publishedBy
                    color: Skin.dangerText
                    font.family: Skin.bodyFont; font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.maximumWidth: 260
                }
                Text { textFormat: Text.PlainText; visible: live.viewers > 0; text: live.viewers + " watching"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                Item { Layout.fillWidth: true }
                IconButton {
                    iconPath: "M13 2L4 14h7l-1 8 9-12h-7z"
                    label: "Zap " + live.host
                    onClicked: view.Window.window.openZap(live.hostPubkey, live.eventId, live.host)
                }
                IconButton {
                    id: shareBtn
                    visible: live.naddr.length > 0
                    iconPath: Icons.share
                    label: live.room ? "Share this room" : "Share this stream"
                    onClicked: shareMenu.popup(shareBtn, 0, shareBtn.height)
                    // Test hook (--ephemeral only): --tap=share opens this menu.
                    Timer {
                        running: shareBtn.visible && view.Window.window && view.Window.window.arg && view.Window.window.arg("tap") === "share"
                        interval: 800
                        onTriggered: shareMenu.popup(shareBtn, 0, shareBtn.height)
                    }
                    PopMenu {
                        id: shareMenu
                        PopItem { text: "Copy Nostr link"; onTriggered: view.Window.window.copyText("nostr:" + live.naddr) }
                        PopItem { text: live.room ? "Copy Nests link" : "Copy zap.stream link"; visible: live.webUrl.length > 0; height: visible ? implicitHeight : 0
                            onTriggered: view.Window.window.copyText(live.webUrl) }
                        PopItem { text: "Share as a note…"
                            onTriggered: view.Window.window.quoteAddress(live.naddr, live.title.length > 0 ? live.title : (live.room ? "Audio room" : "Live stream"), live.host) }
                    }
                }
                Button {
                    id: webBtn
                    visible: live.room && live.webUrl.length > 0
                    text: "Open in Nests  ↗"
                    onClicked: Qt.openUrlExternally(live.webUrl)
                    contentItem: Text { textFormat: Text.PlainText; text: webBtn.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
                    background: Rectangle { color: "transparent"; border.width: webBtn.visualFocus ? 2 : 0; border.color: Skin.link }
                }
            }
            // Zap goal (NIP-75): what it's for and how far along.
            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: 4
                visible: live.goalTarget > 0
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    Text { Layout.fillWidth: true; text: "⚡ " + live.goal; textFormat: Text.PlainText; elide: Text.ElideRight
                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    Text { textFormat: Text.PlainText; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                        text: live.goalRaised.toLocaleString(Qt.locale(), "f", 0) + " of " + live.goalTarget.toLocaleString(Qt.locale(), "f", 0) + " sats" }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 6
                    radius: 3
                    color: Skin.inset
                    border.width: 1
                    border.color: Skin.line
                    Rectangle {
                        width: parent.width * Math.min(1, live.goalTarget > 0 ? live.goalRaised / live.goalTarget : 0)
                        height: parent.height
                        radius: 3
                        color: Skin.accent
                    }
                    Accessible.role: Accessible.ProgressBar
                    Accessible.name: "Zap goal " + live.goalRaised + " of " + live.goalTarget + " sats"
                }
            }
            Text {
                Layout.fillWidth: true
                visible: text.length > 0
                text: live.summary
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
            }
        }
        // Theatre, rooms and ended streams: the details sit at the top.
        Item { Layout.fillHeight: true; visible: view.wide && (live.room || live.status === "ended" || live.streamUrl.length === 0) }
      }

      ColumnLayout {
        id: chatPane
        Layout.fillWidth: !view.wide
        Layout.preferredWidth: view.wide ? 380 : -1
        Layout.fillHeight: true
        spacing: 0
        // A line above the chat, or beside it in theatre.
        Rectangle { visible: !view.wide; Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        ListView {
            id: chatList
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 4
            topMargin: 8
            bottomMargin: 8
            model: view.chat
            ScrollBar.vertical: ScrollBar {}
            onCountChanged: Qt.callLater(() => chatList.positionViewAtEnd())
            delegate: Text {
                id: line
                required property var modelData
                width: chatList.width
                leftPadding: 14
                rightPadding: 14
                textFormat: Text.RichText
                wrapMode: Text.Wrap
                // Names are escaped by Rust; zaps get a highlight.
                text: (modelData.sats > 0 ? "<b>⚡ " + modelData.sats + "</b> " : "")
                      + "<span style=\"color:" + Skin.textMuted + "\">" + modelData.name.replace(/&/g, "&amp;").replace(/</g, "&lt;") + "</span>  "
                      + modelData.html.split("#010203").join(Skin.link.toString())
                color: modelData.sats > 0 ? Skin.accent : Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
                onLinkActivated: (link) => view.linkActivated(link)
            }
            Text {
                textFormat: Text.PlainText
                anchors.centerIn: parent
                visible: chatList.count === 0
                text: "No chat yet."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
        }
        Text {
            textFormat: Text.PlainText
            visible: live.error.length > 0
            Layout.leftMargin: 14
            text: live.error
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        TextField {
            id: chatBox
            Layout.fillWidth: true
            Layout.margins: 10
            placeholderText: "Say something in the chat"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            onAccepted: live.send(text)
            background: Rectangle { implicitHeight: 36; color: Skin.inset; radius: Skin.pill > 0 ? 18 : 2
                border.width: chatBox.activeFocus ? 2 : 1; border.color: chatBox.activeFocus ? Skin.link : Skin.line }
            SpellCheck { id: chatSpell; editor: chatBox }
            ContextMenu.menu: chatSpell.menu
            ContextMenu.onRequested: (p) => chatSpell.prepare(p)
        }
      }
    }
    // Theatre: a line between the stage and the chat.
    Rectangle { visible: view.wide && live.state === "ready"; x: chatPane.x; y: 0; width: 1; height: view.height; color: Skin.line }
}
