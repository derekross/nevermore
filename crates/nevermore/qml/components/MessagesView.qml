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
    Timer { id: testType; property string q: ""; interval: 6000; onTriggered: who.text = q }
    // Test mode: --newmsg=<query> opens the picker and searches.
    Component.onCompleted: {
        const w = Window.window
        const q = w && w.arg ? w.arg("newmsg") : ""
        if (q.length > 0) { picker.open(); testType.q = q; testType.start() }
    }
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
            Button {
                id: readAllButton
                visible: messages.unreadCount > 0 && !view.requests
                text: "Mark all read"
                onClicked: messages.markAllRead()
                Accessible.name: "Mark all conversations as read"
                contentItem: Text { textFormat: Text.PlainText; text: readAllButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 32; implicitWidth: readAllButton.contentItem.implicitWidth + 24; radius: Skin.pill > 0 ? 16 : 0
                    color: readAllButton.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
                    border.width: readAllButton.visualFocus ? 2 : 1; border.color: readAllButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: newButton
                text: "New message"
                onClicked: picker.open()
                Accessible.name: "Write a message to someone new"
                contentItem: RowLayout {
                    spacing: 6
                    Icon { path: Icons.compose; color: Skin.onAccent; size: 16 }
                    Text { textFormat: Text.PlainText; text: newButton.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold }
                }
                background: Rectangle { implicitHeight: 32; radius: Skin.pill > 0 ? 16 : 0; color: Skin.accent
                    border.width: newButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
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

    // Start a conversation: find someone (your network first, then search
    // relays), or paste their npub / nprofile.
    Popup {
        id: picker
        parent: view
        x: (view.width - width) / 2
        y: 56
        width: Math.min(view.width - 24, 380)
        height: Math.min(view.height - 80, 420)
        modal: true
        focus: true
        padding: 12
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        // Opaque underneath: some skins' raised surface is translucent.
        background: Rectangle {
            color: Skin.bg; radius: Skin.radius / 2
            Rectangle { anchors.fill: parent; color: Skin.surfaceRaised; radius: parent.radius; border.width: 1; border.color: Skin.lineActive }
        }
        readonly property var results: {
            let r
            try { r = JSON.parse(Actions.mentionsJson || "{}") } catch (e) { r = {} }
            return r.query === who.text.trim().replace(/^@/, "") ? (r.items || []) : []
        }
        function start(hex) { picker.close(); view.openConversation(hex) }
        function tryPasted() {
            const spec = Nav.resolve(who.text.trim())
            if (spec.startsWith("profile:")) { start(spec.slice(8)); return true }
            if (spec === "secret") { who.text = ""; Actions.notify("That's a secret key. Never share it, and treat that key as compromised."); return true }
            return false
        }
        onOpened: { who.text = ""; who.forceActiveFocus() }
        Timer { id: lookup; interval: 150; onTriggered: { const q = who.text.trim().replace(/^@/, ""); if (q.length > 0) Actions.suggestMentions(q) } }
        contentItem: ColumnLayout {
            spacing: 8
            Text { textFormat: Text.PlainText; text: "New message"; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: Skin.bodySize + 3; font.weight: Skin.titleWeight }
            TextField {
                id: who
                Layout.fillWidth: true
                placeholderText: "Name, or paste an npub"
                placeholderTextColor: Skin.textMuted
                color: Skin.text; font.family: Skin.bodyFont
                onTextChanged: if (!picker.tryPasted()) lookup.restart()
                Keys.onReturnPressed: if (!picker.tryPasted() && picker.results.length > 0) picker.start(picker.results[0].pubkey)
                Keys.onDownPressed: whoList.forceActiveFocus()
                background: Rectangle { implicitHeight: 36; color: Skin.inset; radius: Skin.pill > 0 ? 18 : 2
                    border.width: who.activeFocus ? 2 : 1; border.color: who.activeFocus ? Skin.link : Skin.line }
                Accessible.name: "Who to message"
            }
            ListView {
                id: whoList
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: picker.results
                keyNavigationEnabled: true
                delegate: ItemDelegate {
                    id: pickRow
                    required property var modelData
                    required property int index
                    width: ListView.view.width
                    highlighted: ListView.isCurrentItem && whoList.activeFocus
                    onClicked: picker.start(modelData.pubkey)
                    Keys.onReturnPressed: picker.start(modelData.pubkey)
                    Accessible.name: "Message " + modelData.name
                    background: Rectangle { color: pickRow.hovered || pickRow.highlighted ? Skin.inset : "transparent"; radius: Skin.radius / 3 }
                    contentItem: RowLayout {
                        spacing: 10
                        Rectangle {
                            width: 32; height: 32; radius: 16; color: Skin.inset; clip: true
                            Text { anchors.centerIn: parent; textFormat: Text.PlainText; text: (pickRow.modelData.name || "?").charAt(0).toUpperCase(); color: Skin.textMuted; font.family: Skin.bodyFont }
                            Image { anchors.fill: parent; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 64
                                source: (pickRow.modelData.follow || MediaPrefs.strangerMedia) ? (pickRow.modelData.picture || "") : "" }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Text { Layout.fillWidth: true; textFormat: Text.PlainText; text: pickRow.modelData.name; elide: Text.ElideRight; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14 }
                            Text { Layout.fillWidth: true; visible: text.length > 0; textFormat: Text.PlainText; elide: Text.ElideRight
                                text: (pickRow.modelData.follow ? "You follow them" : "") + (pickRow.modelData.follow && pickRow.modelData.nip05 ? " · " : "") + (pickRow.modelData.nip05 || "")
                                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                        }
                    }
                }
            }
            Text {
                visible: who.text.trim().length > 0 && picker.results.length === 0
                textFormat: Text.PlainText
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: "No one found yet. Keep typing, or paste their npub."
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
            }
        }
    }
}
