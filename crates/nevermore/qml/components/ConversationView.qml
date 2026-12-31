import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import QtMultimedia
import app.nevermore

// One conversation: messages oldest to newest, and a box to write.
Item {
    id: view
    property string conversation: ""
    // People you trust say someone here has a compromised key.
    property string keyWarning: ""
    onConversationChanged: { keyWarning = ""; if (conversation.length > 0) Actions.checkKeyWarning(conversation) }
    Component.onCompleted: if (conversation.length > 0) Actions.checkKeyWarning(conversation)
    Connections {
        target: Actions
        function onKeyWarning(keys, warning) { if (keys === conversation) keyWarning = warning }
    }
    signal linkActivated(string link)
    readonly property alias title: messages.title

    Messages {
        id: messages
        Component.onCompleted: { open(view.conversation); sync() }
        onSent: box.text = ""
        // Pictures and sound play here; anything else opens in its app.
        onChanged: if (error.length > 0) view.opening = ""
        onFileOpened: (id, url) => {
            view.opening = ""
            const o = Object.assign({}, view.opened); o[id] = url; view.opened = o
            const m = view.list.find(x => x.id === id)
            // Video and PDFs open in their app. Any other type (it could be
            // a script or launcher in disguise) only shows its folder.
            if (m && !/^(image|audio)\//.test(m.file_type)) view.openSafely(url, m.file_type)
        }
    }
    // Video and PDFs open in their app. Any other type (it could be a script
    // or launcher in disguise) only shows its folder.
    // The type is the sender's word; the file's ending is ours (only known
    // types get one, the rest are ".bin"), so both must agree.
    function openSafely(url, type) {
        const known = /\.(jpg|png|gif|webp|mp4|webm|ogg|mp3|m4a|wav|weba|pdf)$/i.test(url)
        if (known && /^(image\/|audio\/|video\/|application\/pdf$)/.test(type)) Qt.openUrlExternally(url)
        else Qt.openUrlExternally(url.substring(0, url.lastIndexOf("/") + 1))
    }
    /// Decrypted files: message id -> local file URL.
    property var opened: ({})
    property string opening: ""
    function hostOf(u) { const m = /^https?:\/\/([^\/]+)/.exec(u); return m ? m[1] : "?" }
    function kindOf(t) { return /^image\//.test(t) ? "Picture" : /^audio\//.test(t) ? "Voice message" : /^video\//.test(t) ? "Video" : "File" }
    readonly property var list: JSON.parse(messages.messagesJson || "[]")

    function time(t) {
        const d = new Date(t * 1000)
        const today = new Date().toDateString() === d.toDateString()
        return today ? d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat) : d.toLocaleString(Qt.locale(), Locale.ShortFormat)
    }

    // Who you're talking to (not you).
    readonly property var people: { try { return JSON.parse(messages.peopleJson || "[]") } catch (e) { return [] } }
    readonly property var person: people.length > 0 ? people[0] : null

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Their picture and name (click for their profile), and more in ⋯.
        Rectangle {
            visible: view.person !== null
            Layout.fillWidth: true
            Layout.preferredHeight: 56
            color: personHover.hovered ? Skin.surfaceRaised : "transparent"
            RowLayout {
                anchors { fill: parent; leftMargin: 14; rightMargin: 6 }
                spacing: 10
                Avatar {
                    size: 36
                    url: view.person ? view.person.picture : ""
                    shape: view.person ? view.person.shape : ""
                    name: view.person ? view.person.name : ""
                    // Requests come from outside your network: pictures wait.
                    allowed: (!messages.request && !!view.person && !!view.person.followed) || MediaPrefs.strangerMedia
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    Text {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        text: view.people.map(p => p.name).join(", ")
                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize; font.weight: Font.DemiBold
                    }
                    Text {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        text: view.people.length > 1 ? view.people.length + " people" : "View profile"
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                    }
                }
                IconButton {
                    iconPath: "M5 12h.01M12 12h.01M19 12h.01"
                    label: "More"
                    onClicked: personMenu.popup()
                    PopMenu {
                        id: personMenu
                        PopItem { text: "View profile"; onTriggered: view.linkActivated("profile:" + view.person.pubkey) }
                        PopItem { text: "Copy npub"; onTriggered: view.Window.window.copyText(Nav.link("npub", view.person.pubkey)) }
                        PopSeparator {}
                        PopItem { danger: true; text: "Mute " + (view.person ? view.person.name : ""); onTriggered: Actions.mute("person", view.person.pubkey, true) }
                        PopItem { danger: true; text: "Report…"; onTriggered: view.Window.window.openReport(view.person.pubkey, "", view.person.name) }
                    }
                }
            }
            HoverHandler { id: personHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: if (view.person) view.linkActivated("profile:" + view.person.pubkey) }
            Accessible.role: Accessible.Button
            Accessible.name: view.person ? "View " + view.person.name + "'s profile" : ""
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Skin.line }
        }

        Rectangle {
            visible: messages.request
            Layout.fillWidth: true
            Layout.preferredHeight: reqText.implicitHeight + 20
            color: Skin.inset
            Text {
                textFormat: Text.PlainText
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
                    textFormat: Text.PlainText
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
                    readonly property bool isFile: msg.modelData.file_url.length > 0
                    readonly property string local: view.opened[msg.modelData.id] || ""
                    readonly property var invoices: msg.modelData.invoices || []
                    width: Math.min(maxW, Math.max(isFile ? fileBox.implicitWidth : body.implicitWidth, stamp.implicitWidth,
                                                   invoices.length > 0 ? 320 : 0) + 24)
                    height: (isFile ? fileBox.implicitHeight : body.implicitHeight) + invoiceBox.height + stamp.implicitHeight + 18
                    x: msg.mine ? thread.width - width - 12 : 12
                    radius: Skin.pill > 0 ? 14 : Math.max(2, Skin.radius / 3)
                    color: msg.mine ? Qt.rgba(Skin.accent.r, Skin.accent.g, Skin.accent.b, 0.28) : Skin.surfaceRaised
                    border.width: Skin.borderWidth > 1 ? 1 : 0
                    border.color: Skin.line
                    // A file: encrypted until you open it.
                    ColumnLayout {
                        id: fileBox
                        visible: bubble.isFile
                        x: 12; y: 8
                        width: bubble.maxW - 24
                        spacing: 6
                        RowLayout {
                            visible: bubble.local.length === 0
                            spacing: 10
                            Text { textFormat: Text.PlainText; text: "📎 " + view.kindOf(msg.modelData.file_type); color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1 }
                            Button {
                                id: openBtn
                                text: view.opening === msg.modelData.id ? "Opening…" : "Open"
                                enabled: view.opening !== msg.modelData.id
                                onClicked: { view.opening = msg.modelData.id; messages.openFile(msg.modelData.id) }
                                ToolTip.visible: hovered
                                ToolTip.text: "Downloads it from " + view.hostOf(msg.modelData.file_url) + " and decrypts it here"
                                contentItem: Text { textFormat: Text.PlainText; text: openBtn.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
                                background: Rectangle { color: "transparent"; border.width: openBtn.visualFocus ? 2 : 0; border.color: Skin.link }
                            }
                        }
                        Image {
                            visible: bubble.local.length > 0 && /^image\//.test(msg.modelData.file_type)
                            Layout.preferredWidth: Math.min(260, fileBox.width)
                            Layout.preferredHeight: visible && implicitWidth > 0 ? Layout.preferredWidth * implicitHeight / implicitWidth : 0
                            source: visible ? bubble.local : ""
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                            TapHandler { onTapped: view.openSafely(bubble.local, msg.modelData.file_type) }
                            HoverHandler { cursorShape: Qt.PointingHandCursor }
                        }
                        Loader {
                            active: bubble.local.length > 0 && /^audio\//.test(msg.modelData.file_type)
                            sourceComponent: RowLayout {
                                spacing: 8
                                MediaPlayer { id: voice; source: bubble.local; audioOutput: AudioOutput {} }
                                Button {
                                    id: playBtn
                                    text: voice.playbackState === MediaPlayer.PlayingState ? "Pause" : "Play"
                                    onClicked: voice.playbackState === MediaPlayer.PlayingState ? voice.pause() : voice.play()
                                    contentItem: Text { textFormat: Text.PlainText; text: playBtn.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13 }
                                    background: Rectangle { color: "transparent"; border.width: playBtn.visualFocus ? 2 : 0; border.color: Skin.link }
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    text: "🎙 " + Math.round(voice.position / 1000) + " / " + Math.round(voice.duration / 1000) + " s"
                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                                }
                            }
                        }
                        Text {
                            textFormat: Text.PlainText
                            visible: bubble.local.length > 0 && !/^(image|audio)\//.test(msg.modelData.file_type)
                            text: "📎 Opened in its app"
                            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                            TapHandler { onTapped: view.openSafely(bubble.local, msg.modelData.file_type) }
                        }
                    }
                    Text {
                        id: body
                        visible: !bubble.isFile
                        x: 12; y: 8
                        width: Math.min(implicitWidth, bubble.maxW - 24)
                        textFormat: Text.RichText
                        text: msg.modelData.html
                        Component.onCompleted: text = text.split("#010203").join(Skin.link.toString())
                        color: Skin.text
                        wrapMode: Text.Wrap
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize - 1
                        onLinkActivated: (link) => view.linkActivated(link)
                        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor }
                    }
                    // Lightning invoices from the message.
                    Column {
                        id: invoiceBox
                        x: 12
                        y: body.y + body.height + 6
                        width: bubble.width - 24
                        height: bubble.invoices.length > 0 ? implicitHeight + 6 : 0
                        spacing: 6
                        Repeater {
                            model: bubble.isFile ? [] : bubble.invoices
                            InvoiceCard {
                                required property string modelData
                                width: invoiceBox.width
                                invoice: modelData
                                from: msg.mine ? "" : msg.modelData.name
                            }
                        }
                    }
                    Text {
                        textFormat: Text.PlainText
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
            textFormat: Text.PlainText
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

        Text {
            textFormat: Text.PlainText
            visible: recorder.active
            Layout.leftMargin: 14
            text: "● Recording… " + (recorder.item ? Math.round(recorder.item.duration / 1000) : 0) + " s (press ■ to send)"
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        Text {
            textFormat: Text.PlainText
            visible: keyWarning.length > 0
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 14
            wrapMode: Text.Wrap
            text: "⚠ " + keyWarning
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 10
            spacing: 8
            IconButton {
                iconPath: "M16.5 6.5 l-7.8 7.8 a2 2 0 0 0 2.8 2.8 l7.8 -7.8 a4 4 0 0 0 -5.7 -5.7 L5.8 11.4 a6 6 0 0 0 8.5 8.5 L21 13.2"
                label: "Send a file (encrypted)"
                enabled: !messages.sending && !recorder.active
                onClicked: filePicker.open()
            }
            IconButton {
                iconPath: recorder.active ? "M6 6h12v12H6z" : "M12 3 a3 3 0 0 0 -3 3 v6 a3 3 0 0 0 6 0 V6 a3 3 0 0 0 -3 -3 zM5 11 a7 7 0 0 0 14 0 M12 18 v3"
                label: recorder.active ? "Stop and send the voice message" : "Record a voice message"
                selected: recorder.active
                enabled: !messages.sending
                onClicked: recorder.active ? recorder.item.stop() : recorder.active = true
            }
            ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(120, Math.max(38, box.implicitHeight))
                TextArea {
                    id: box
                    cursorDelegate: Caret { textArea: box }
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
                    SpellCheck { id: boxSpell; editor: box }
                    ContextMenu.menu: boxSpell.menu
                    ContextMenu.onRequested: (p) => boxSpell.prepare(p)
                }
            }
            Button {
                id: sendButton
                text: messages.sending ? "Sending…" : "Send"
                enabled: box.text.trim().length > 0 && !messages.sending
                onClicked: messages.send(box.text)
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendButton.text; color: sendButton.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 38; implicitWidth: 80; radius: Skin.pill > 0 ? 19 : 0
                    color: sendButton.enabled ? Skin.accent : "transparent"; border.width: 1; border.color: sendButton.enabled ? Skin.accent : Skin.line }
            }
        }
    }

    // Test hook (demo): --sendfile=<path> sends it, then opens it.
    Timer {
        running: (view.Window.window && view.Window.window.arg ? view.Window.window.arg("sendfile") : "").length > 0
        interval: 4000
        onTriggered: { messages.sendFile(view.Window.window.arg("sendfile")); openLast.start() }
    }
    Timer {
        id: openLast
        interval: 6000
        onTriggered: { const f = view.list.filter(m => m.file_url.length > 0); if (f.length > 0) messages.openFile(f[f.length - 1].id) }
    }
    FileDialog {
        id: filePicker
        title: "Send a file"
        onAccepted: messages.sendFile(selectedFile.toString())
    }
    // The microphone is only opened while recording.
    Loader {
        id: recorder
        active: false
        sourceComponent: Item {
            readonly property real duration: rec.duration
            function stop() { rec.stop() }
            CaptureSession {
                audioInput: AudioInput {}
                recorder: MediaRecorder {
                    id: rec
                    outputLocation: messages.recordingUrl()
                    mediaFormat { fileFormat: MediaFormat.Ogg; audioCodec: MediaFormat.AudioCodec.Opus }
                    onRecorderStateChanged: {
                        if (recorderState === MediaRecorder.StoppedState && actualLocation.toString().length > 0) {
                            messages.sendFile(actualLocation.toString())
                            recorder.active = false
                        }
                    }
                    onErrorOccurred: (error, msg) => { recorder.active = false }
                }
            }
            Component.onCompleted: rec.record()
        }
    }
}
