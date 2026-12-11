import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import QtMultimedia
import app.nevermore

// Write a note, or reply to one. Proof of work is optional per post.
Popup {
    id: composer
    // Set when replying: { id, author, content }.
    property var replyTo: null
    // -1 = my default, 0 = off, n = custom bits.
    property int pow: -1

    function compose() { replyTo = null; pow = -1; open() }
    function replyToNote(note) { replyTo = note; pow = -1; open() }
    function pickGif() { gifPicker.open() }

    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.12)
    width: Math.min(680, parent.width - 48)
    modal: true
    focus: true
    padding: 0
    closePolicy: Actions.busy ? Popup.NoAutoClose : (Popup.CloseOnEscape | Popup.CloseOnPressOutside)
    onOpened: editor.forceActiveFocus()
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }

    Connections {
        target: Actions
        function onFinished(ok) { if (ok) { editor.text = ""; mentions.reset(); composer.close() } }
    }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    readonly property int effectiveBits: pow < 0 ? Actions.powBits : pow

    contentItem: ColumnLayout {
        spacing: 12

        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.topMargin: 18
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            text: composer.replyTo ? "Reply to " + composer.replyTo.author : "New note"
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 4
            font.weight: Skin.titleWeight
            elide: Text.ElideRight
            Accessible.role: Accessible.Heading
        }

        Text {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: composer.replyTo !== null
            text: composer.replyTo ? composer.replyTo.content : ""
            textFormat: Text.PlainText
            maximumLineCount: 3
            elide: Text.ElideRight
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: 160
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            TextArea {
                id: editor
                enabled: !Actions.busy
                wrapMode: TextEdit.Wrap
                placeholderText: composer.replyTo ? "Write your reply" : "What's on your mind?"
                placeholderTextColor: Skin.textMuted
                color: Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize + 1
                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                    border.width: editor.activeFocus ? 2 : 1; border.color: editor.activeFocus ? Skin.link : Skin.line }
                Accessible.name: composer.replyTo ? "Reply" : "Note"
                Keys.onShortcutOverride: (e) => mentions.override(e)
                Keys.onPressed: (e) => {
                    if (mentions.key(e)) return
                    if ((e.modifiers & Qt.ControlModifier) && (e.key === Qt.Key_Return || e.key === Qt.Key_Enter)) {
                        composer.send(); e.accepted = true
                    }
                }
                MentionPopup { id: mentions; editor: editor }
            }
        }

        // Attachments: uploaded to your Blossom servers (metadata removed).
        Flow {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: JSON.parse(Actions.attachmentsJson || "[]")
                Rectangle {
                    required property var modelData
                    required property int index
                    width: 96; height: 96
                    radius: Skin.radius / 3
                    color: Skin.inset
                    border.width: 1; border.color: Skin.line
                    clip: true
                    AnimatedImage { anchors.fill: parent; anchors.margins: 1; visible: modelData.mime.startsWith("image/")
                        source: visible ? modelData.url : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 200 }
                    Text {
                        textFormat: Text.PlainText; anchors.centerIn: parent; visible: !modelData.mime.startsWith("image/"); text: modelData.mime.split("/")[0]
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    IconButton { anchors.top: parent.top; anchors.right: parent.right; iconPath: Icons.close; label: "Remove attachment"
                        onClicked: Actions.removeAttachment(index) }
                }
            }
            Button {
                id: attachButton
                enabled: !Actions.uploading && !Actions.busy
                text: Actions.uploading ? "Uploading…" : "Add photo or video"
                onClicked: fileDialog.open()
                contentItem: Text {
                    textFormat: Text.PlainText; text: attachButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 32; implicitWidth: attachButton.contentItem.implicitWidth + 24
                    radius: Skin.pill > 0 ? 16 : 0; color: "transparent"
                    border.width: attachButton.visualFocus ? 2 : 1; border.color: attachButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: gifButton
                enabled: !Actions.busy
                text: "GIF"
                Accessible.name: "Add a GIF"
                onClicked: gifPicker.open()
                contentItem: Text {
                    textFormat: Text.PlainText; text: gifButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 32; implicitWidth: 56
                    radius: Skin.pill > 0 ? 16 : 0; color: "transparent"
                    border.width: gifButton.visualFocus ? 2 : 1; border.color: gifButton.visualFocus ? Skin.link : Skin.line }
            }
        }
        // Voice note (NIP-A0): record, then it's uploaded and posted.
        Button {
            id: voiceButton
            Layout.leftMargin: 20
            enabled: !Actions.busy && !Actions.uploading
            readonly property bool recording: voiceRecorder.active
            text: recording ? "■ Stop and " + (composer.replyTo ? "send" : "post") + "  " + voiceRecorder.clock : "🎙 Voice note"
            Accessible.name: recording ? "Stop recording and post the voice note" : "Record a voice note"
            onClicked: recording ? voiceRecorder.item.finish() : voiceRecorder.active = true
            contentItem: Text {
                textFormat: Text.PlainText; text: voiceButton.text; color: voiceButton.recording ? Skin.dangerText : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitHeight: 32; implicitWidth: voiceButton.contentItem.implicitWidth + 24
                radius: Skin.pill > 0 ? 16 : 0; color: "transparent"
                border.width: voiceButton.visualFocus || voiceButton.recording ? 2 : 1
                border.color: voiceButton.recording ? Skin.danger : voiceButton.visualFocus ? Skin.link : Skin.line }
        }
        // The microphone is open only while recording; a minute at most.
        Loader {
            id: voiceRecorder
            active: false
            property string clock: "0:00"
            property bool discard: false
            sourceComponent: Item {
                function finish() { rec.stop() }
                CaptureSession {
                    audioInput: AudioInput {}
                    recorder: MediaRecorder {
                        id: rec
                        outputLocation: Actions.voiceRecordingUrl()
                        mediaFormat { fileFormat: MediaFormat.Mpeg4Audio; audioCodec: MediaFormat.AudioCodec.AAC }
                        onDurationChanged: {
                            const s = Math.floor(duration / 1000)
                            voiceRecorder.clock = Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0")
                            if (duration >= 60000) stop()
                        }
                        onRecorderStateChanged: {
                            if (recorderState === MediaRecorder.StoppedState && actualLocation.toString().length > 0) {
                                if (voiceRecorder.discard) Actions.discardRecording(actualLocation.toString())
                                else Actions.postVoice(actualLocation.toString(), duration, composer.replyTo ? composer.replyTo.id : "")
                                voiceRecorder.active = false
                            }
                        }
                        onErrorOccurred: (error, msg) => { Actions.notify("Couldn't record: " + msg); voiceRecorder.active = false }
                    }
                }
                Component.onCompleted: rec.record()
            }
            onActiveChanged: if (active) { clock = "0:00"; discard = false }
        }
        GifPicker { id: gifPicker }
        FileDialog {
            id: fileDialog
            title: "Attach a file"
            nameFilters: ["Photos and videos (*.jpg *.jpeg *.png *.gif *.webp *.avif *.mp4 *.webm *.mov)", "All files (*)"]
            onAccepted: Actions.attach(selectedFile.toString())
        }

        // Proof of work: a small switch; the amount shows only when it's on.
        RowLayout {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            spacing: 10
            Toggle {
                text: "Proof of work"
                enabled: !Actions.busy
                checked: composer.effectiveBits > 0
                onToggled: composer.pow = checked ? (Actions.powBits > 0 ? Actions.powBits : 16) : 0
                Accessible.name: "Add proof of work to this post"
            }
            Stepper {
                visible: composer.effectiveBits > 0
                from: 1; to: 32
                value: Math.max(1, composer.effectiveBits)
                onValueModified: composer.pow = value
                implicitHeight: 26
                font.pixelSize: 12
                Accessible.name: "Proof of work bits"
            }
            Text {
                textFormat: Text.PlainText
                visible: composer.effectiveBits > 0
                text: "bits · " + Actions.powEstimate(composer.effectiveBits)
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        RowLayout {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.bottomMargin: 16
            spacing: 10
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: Actions.busy ? Actions.progress : "Your signer will ask you to approve.  Ctrl+Enter to post."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 13
                elide: Text.ElideRight
            }
            Button {
                id: cancelButton
                text: voiceRecorder.active ? "Discard" : Actions.busy ? "Stop" : "Cancel"
                onClicked: {
                    if (voiceRecorder.active) { voiceRecorder.discard = true; voiceRecorder.item.finish(); return }
                    Actions.busy ? Actions.cancel() : composer.close()
                }
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0; color: "transparent"
                    border.width: cancelButton.visualFocus ? 2 : 1; border.color: cancelButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: sendButton
                enabled: !Actions.busy && !Actions.uploading && (editor.text.trim().length > 0 || (Actions.attachmentsJson !== "[]" && Actions.attachmentsJson !== ""))
                text: composer.replyTo ? "Reply" : "Post"
                onClicked: composer.send()
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendButton.text; color: sendButton.enabled ? Skin.onAccent : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0
                    color: sendButton.enabled ? Skin.accent : Skin.surfaceRaised
                    border.width: sendButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }

    // Test hook: send `text` with `bits` of proof of work.
    // Test hook: type `text` (e.g. "gm @ma") to see suggestions.
    function testType(text) { typeLater.text = text; typeLater.start() }
    Timer { id: typeLater; property string text; interval: 6000
        onTriggered: { editor.forceActiveFocus(); editor.insert(editor.cursorPosition, text) } }
    function testMentionPost(rest) { mentionPost.rest = rest; mentionPost.start() }
    Timer { id: mentionPost; property string rest; interval: 10000
        onTriggered: { mentions.accept(0); editor.insert(editor.cursorPosition, rest); composer.send() } }
    function testSend(text, bits) { editor.text = text; pow = bits; send() }
    // Test hook (--voice, ephemeral only): record for `ms`, then post.
    function testVoice(ms) { voiceRecorder.active = true; voiceStop.interval = ms; voiceStop.start() }
    Timer { id: voiceStop; onTriggered: if (voiceRecorder.item) voiceRecorder.item.finish() }
    function send() {
        if (!sendButton.enabled) return
        const text = mentions.expand(editor.text)
        if (replyTo) Actions.reply(replyTo.id, text, pow)
        else Actions.post(text, pow)
    }
}
