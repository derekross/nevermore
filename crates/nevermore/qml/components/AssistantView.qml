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

    // Questions to ask in turn (several only from tests: "a\n---\nb").
    property var queue: []
    Assistant {
        id: assistant
        Component.onCompleted: { view.queue = view.initial.split("\n---\n").filter(q => q.length > 0); view.next() }
        onBusyChanged: if (!busy) view.next()
    }
    /// Ask a question (after the one being answered, if any).
    function ask(q) { if (q.length > 0) { queue = queue.concat([q]); next() } }
    function next() { if (queue.length > 0 && !assistant.busy) { const q = queue[0]; queue = queue.slice(1); assistant.ask(q) } }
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
                                // What to be careful about: always whole.
                                Text {
                                    Layout.fillWidth: true
                                    visible: (prop.modelData.warning || "").length > 0
                                    text: "⚠ " + (prop.modelData.warning || "")
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap
                                    color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12; font.weight: Font.DemiBold
                                }
                                Text {
                                    Layout.fillWidth: true
                                    visible: prop.modelData.to_text.length > 0
                                    text: prop.modelData.to_text
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight
                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                                }
                                // Exactly what would be posted.
                                Rectangle {
                                    visible: prop.modelData.kind !== "column" || prop.modelData.detail.length > 0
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
                                // A proposed column: what it reads, and what it shows now.
                                Repeater {
                                    model: prop.modelData.kind === "column" ? prop.modelData.sources : []
                                    Text {
                                        required property string modelData
                                        Layout.fillWidth: true
                                        text: "• " + modelData
                                        textFormat: Text.PlainText; wrapMode: Text.Wrap
                                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12
                                    }
                                }
                                Text {
                                    visible: prop.modelData.kind === "column"
                                    Layout.topMargin: 4
                                    text: !prop.modelData.preview ? "" : prop.modelData.preview.length === 0
                                          ? "Nothing to show right now. Ask Lenore to widen it, or add it anyway."
                                          : "Preview: what it shows right now"
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap
                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12; font.weight: Font.DemiBold
                                }
                                Rectangle {
                                    visible: prop.modelData.kind === "column" && prop.modelData.preview.length > 0
                                    Layout.fillWidth: true
                                    implicitHeight: Math.min(previewList.implicitHeight + 8, 260)
                                    color: Skin.inset
                                    radius: 4
                                    Flickable {
                                        anchors.fill: parent; anchors.margins: 4
                                        clip: true
                                        contentHeight: previewList.implicitHeight
                                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                                        ColumnLayout {
                                            id: previewList
                                            width: parent.width - 10
                                            spacing: 6
                                            Repeater {
                                                model: prop.modelData.kind === "column" ? prop.modelData.preview : []
                                                ColumnLayout {
                                                    required property var modelData
                                                    Layout.fillWidth: true
                                                    spacing: 1
                                                    Text { Layout.fillWidth: true; textFormat: Text.PlainText; elide: Text.ElideRight
                                                        text: modelData.author; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 11 }
                                                    Text { Layout.fillWidth: true; textFormat: Text.PlainText; wrapMode: Text.Wrap; maximumLineCount: 3; elide: Text.ElideRight
                                                        text: modelData.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12 }
                                                }
                                            }
                                        }
                                    }
                                }
                                CheckBox {
                                    id: shareBox
                                    visible: prop.modelData.kind === "column"
                                    checked: true
                                    text: "Also share it publicly (your signer will ask)"
                                    contentItem: Text { leftPadding: shareBox.indicator.width + 6; text: shareBox.text; textFormat: Text.PlainText
                                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter }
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
                                        text: prop.modelData.kind === "column" ? "Add to deck" : "Approve and sign"
                                        onClicked: prop.modelData.kind === "column" ? assistant.approveColumn(prop.modelData.id, shareBox.checked)
                                                                                    : assistant.approve(prop.modelData.id)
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
            // Follow the answer as it's written, unless you've scrolled up to read.
            property bool following: true
            onMovementEnded: following = atYEnd
            onCountChanged: { following = true; Qt.callLater(() => list.positionViewAtEnd()) }
            onContentHeightChanged: if (following) Qt.callLater(() => list.positionViewAtEnd())
            header: Text {
                textFormat: Text.PlainText
                width: list.width
                visible: view.chat.length === 0
                height: visible ? implicitHeight + 16 : 0
                leftPadding: 16; rightPadding: 16
                wrapMode: Text.Wrap
                // Decks.assistant follows Settings › Lenore as it changes.
                text: Decks.assistant.length > 0
                      ? "Ask about your network: “What happened overnight?”, “Who's talking about relays?”, “Summarise this thread”. Lenore runs on " + Decks.assistant + " and reads through Nevermore's tools; anything Lenore proposes waits here for your approval."
                      : "Lenore isn't set up yet. Install Claude Code or OpenCode, then choose it in Settings › Lenore."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
            delegate: Item {
                id: turn
                required property var modelData
                width: list.width
                // The answer's bubble appears with its first words.
                visible: turn.modelData.html.length > 0
                height: visible ? bubble.height : 0
                Rectangle {
                    id: bubble
                    readonly property bool mine: turn.modelData.role === "you"
                    x: mine ? list.width - width - 12 : 12
                    width: mine ? Math.min(list.width * 0.8, body.implicitWidth + 24) : list.width - 24
                    readonly property var parts: turn.modelData.parts || null
                    height: (parts ? partsCol.implicitHeight : body.implicitHeight) + 20
                    radius: Skin.pill > 0 ? 14 : 3
                    color: mine ? Qt.alpha(Skin.accent, 0.22) : (turn.modelData.role === "error" ? Skin.dangerSurface : Skin.surfaceRaised)
                    Text {
                        id: body
                        visible: !bubble.parts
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
                    // An answer: its text, with a card for each note it points to.
                    Column {
                        id: partsCol
                        visible: !!bubble.parts
                        x: 12; y: 10
                        width: bubble.width - 24
                        spacing: 8
                        Repeater {
                            model: bubble.parts || []
                            delegate: Loader {
                                id: part
                                required property var modelData
                                width: partsCol.width
                                sourceComponent: part.modelData.note ? noteCard : textPart
                                Component {
                                    id: textPart
                                    Text {
                                        width: part.width
                                        textFormat: Text.RichText
                                        text: (part.modelData.html || "").split("#010203").join(Skin.link.toString())
                                        color: Skin.text
                                        wrapMode: Text.Wrap
                                        font.family: Skin.bodyFont
                                        font.pixelSize: Skin.bodySize - 1
                                        lineHeight: 1.2
                                        onLinkActivated: (link) => view.linkActivated(link)
                                        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
                                    }
                                }
                                Component {
                                    id: noteCard
                                    NotePreview {
                                        width: part.width
                                        note: part.modelData.note
                                        onOpen: (spec) => view.linkActivated(spec)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            footer: Text {
                textFormat: Text.PlainText
                width: list.width
                visible: assistant.busy
                height: visible ? 30 : 0
                leftPadding: 16
                text: (assistant.status.length > 0 ? assistant.status : "Thinking") + "…"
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
                placeholderText: "Ask Lenore…"
                placeholderTextColor: Skin.textMuted
                color: Skin.text
                font.family: Skin.bodyFont
                onAccepted: { if (assistant.busy) return; assistant.ask(text); text = "" }
                background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.pill > 0 ? 19 : 2
                    border.width: box.activeFocus ? 2 : 1; border.color: box.activeFocus ? Skin.link : Skin.line }
                Accessible.name: "Ask Lenore"
                SpellCheck { id: askSpell; editor: box }
                ContextMenu.menu: askSpell.menu
                ContextMenu.onRequested: (p) => askSpell.prepare(p)
            }
            Button {
                id: sendStop
                text: assistant.busy ? "Stop" : "Ask"
                enabled: assistant.busy || box.text.trim().length > 0
                onClicked: { if (assistant.busy) assistant.stop(); else { assistant.ask(box.text); box.text = "" } }
                Accessible.name: assistant.busy ? "Stop the answer" : "Ask"
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendStop.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    color: assistant.busy ? Skin.text : (sendStop.enabled ? Skin.onAccent : Skin.textMuted)
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 38; implicitWidth: 72; radius: Skin.pill > 0 ? 19 : 2
                    color: assistant.busy ? "transparent" : (sendStop.enabled ? Skin.accent : Skin.surfaceRaised)
                    border.width: assistant.busy || sendStop.visualFocus ? 1 : 0
                    border.color: sendStop.visualFocus ? Skin.link : Skin.line }
            }
            IconButton { iconPath: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"; label: "New conversation"; onClicked: assistant.clear() }
        }
    }
}
