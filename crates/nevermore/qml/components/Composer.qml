import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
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
        function onFinished(ok) { if (ok) { editor.text = ""; composer.close() } }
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
                Keys.onPressed: (e) => {
                    if ((e.modifiers & Qt.ControlModifier) && (e.key === Qt.Key_Return || e.key === Qt.Key_Enter)) {
                        composer.send(); e.accepted = true
                    }
                }
            }
        }

        // Attachments: uploaded to your Blossom servers (metadata removed).
        Flow {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.fillWidth: true
            spacing: 8
            visible: !composer.replyTo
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
                    Image { anchors.fill: parent; anchors.margins: 1; visible: modelData.mime.startsWith("image/")
                        source: visible ? modelData.url : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 200 }
                    Text { anchors.centerIn: parent; visible: !modelData.mime.startsWith("image/"); text: modelData.mime.split("/")[0]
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
                contentItem: Text { text: attachButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 32; implicitWidth: attachButton.contentItem.implicitWidth + 24
                    radius: Skin.pill > 0 ? 16 : 0; color: "transparent"
                    border.width: attachButton.visualFocus ? 2 : 1; border.color: attachButton.visualFocus ? Skin.link : Skin.line }
            }
        }
        FileDialog {
            id: fileDialog
            title: "Attach a file"
            nameFilters: ["Photos and videos (*.jpg *.jpeg *.png *.gif *.webp *.avif *.mp4 *.webm *.mov)", "All files (*)"]
            onAccepted: Actions.attach(selectedFile.toString())
        }

        // Proof of work for this post.
        RowLayout {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            spacing: 8
            Text { text: "Proof of work"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
            Repeater {
                model: [
                    { label: "My default" + (Actions.powBits > 0 ? " (" + Actions.powBits + ")" : " (off)"), value: -1 },
                    { label: "Off", value: 0 },
                    { label: "Custom", value: 16 }
                ]
                Button {
                    id: powChoice
                    required property var modelData
                    readonly property bool chosen: modelData.value < 0 ? composer.pow < 0
                                                 : modelData.value === 0 ? composer.pow === 0 : composer.pow > 0
                    enabled: !Actions.busy
                    text: modelData.label
                    onClicked: composer.pow = modelData.value === 16 ? Math.max(16, Actions.powBits) : modelData.value
                    Accessible.name: "Proof of work: " + modelData.label
                    contentItem: Text { text: powChoice.text; color: powChoice.chosen ? Skin.onAccent : Skin.text
                        font.family: Skin.bodyFont; font.pixelSize: 13; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitHeight: 32; implicitWidth: powChoice.contentItem.implicitWidth + 24
                        radius: Skin.pill > 0 ? 16 : 0; color: powChoice.chosen ? Skin.accent : "transparent"
                        border.width: powChoice.visualFocus ? 2 : 1; border.color: powChoice.visualFocus ? Skin.link : Skin.line }
                }
            }
            SpinBox {
                visible: composer.pow > 0
                from: 1; to: 32
                value: Math.max(1, composer.pow)
                onValueModified: composer.pow = value
                Accessible.name: "Proof of work bits"
            }
            Text {
                visible: composer.effectiveBits > 0
                text: Actions.powEstimate(composer.effectiveBits)
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        RowLayout {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.bottomMargin: 16
            spacing: 10
            Text {
                Layout.fillWidth: true
                text: Actions.busy ? Actions.progress : "Your signer will ask you to approve.  Ctrl+Enter to post."
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 13
                elide: Text.ElideRight
            }
            Button {
                id: cancelButton
                text: Actions.busy ? "Stop" : "Cancel"
                onClicked: Actions.busy ? Actions.cancel() : composer.close()
                contentItem: Text { text: cancelButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0; color: "transparent"
                    border.width: cancelButton.visualFocus ? 2 : 1; border.color: cancelButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: sendButton
                enabled: !Actions.busy && !Actions.uploading && (editor.text.trim().length > 0 || (!composer.replyTo && Actions.attachmentsJson !== "[]" && Actions.attachmentsJson !== ""))
                text: composer.replyTo ? "Reply" : "Post"
                onClicked: composer.send()
                contentItem: Text { text: sendButton.text; color: sendButton.enabled ? Skin.onAccent : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0
                    color: sendButton.enabled ? Skin.accent : Skin.surfaceRaised
                    border.width: sendButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }

    function send() {
        if (!sendButton.enabled) return
        if (replyTo) Actions.reply(replyTo.id, editor.text, pow)
        else Actions.post(editor.text, pow)
    }
}
