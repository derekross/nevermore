import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Sign-in: a remote signer only. Nevermore never asks for a secret key.
Rectangle {
    id: signIn
    color: Skin.bg

    readonly property bool busy: Session.state === "connecting" || Session.state === "starting"

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(520, parent.width - 48)
        spacing: 18

        RavenMark { Layout.alignment: Qt.AlignHCenter; size: 64; tiled: true }

        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: "Sign in with your signer"
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize + 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: "Nevermore never sees your secret key. Your signer (Opal, nsec.app, Amber…) approves everything Nevermore signs."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize
        }

        // Unavailable: the keyring or data folder is missing.
        Rectangle {
            Layout.fillWidth: true
            visible: Session.state === "unavailable"
            implicitHeight: unavailableText.implicitHeight + 28
            color: Skin.dangerSurface
            border.color: Skin.danger
            radius: Skin.radius / 2
            Text {
                id: unavailableText
                anchors.fill: parent
                anchors.margins: 14
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: Session.message
                color: Skin.dangerText
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: Session.state !== "unavailable"
            spacing: 18

            // Option 1: the signer opens a nostrconnect:// link (Opal handles these).
            Button {
                id: connectButton
                Layout.fillWidth: true
                Layout.preferredHeight: 48
                enabled: !signIn.busy
                text: "Connect with Opal or another signer"
                onClicked: Session.startConnect()
                contentItem: Text { text: connectButton.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 15
                    font.weight: Font.DemiBold; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { radius: Skin.pill > 0 ? 24 : 0; color: connectButton.enabled ? Skin.accent : Skin.surfaceRaised
                    border.width: connectButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }

            // Shown while a nostrconnect:// link waits for approval.
            ColumnLayout {
                Layout.fillWidth: true
                visible: Session.connectLink.length > 0
                spacing: 8
                Text {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: "Open this link with your signer, then approve Nevermore there."
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: Skin.bodySize
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Button {
                        id: openLink
                        text: "Open in signer"
                        onClicked: Qt.openUrlExternally(Session.connectLink)
                        contentItem: Text { text: openLink.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        background: Rectangle { implicitHeight: 40; implicitWidth: 140; radius: Skin.pill > 0 ? 20 : 0
                            color: "transparent"; border.width: openLink.visualFocus ? 2 : 1; border.color: openLink.visualFocus ? Skin.link : Skin.line }
                    }
                    Button {
                        id: copyLink
                        text: "Copy link"
                        onClicked: { linkField.selectAll(); linkField.copy(); linkField.deselect() }
                        contentItem: Text { text: copyLink.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        background: Rectangle { implicitHeight: 40; implicitWidth: 110; radius: Skin.pill > 0 ? 20 : 0
                            color: "transparent"; border.width: copyLink.visualFocus ? 2 : 1; border.color: copyLink.visualFocus ? Skin.link : Skin.line }
                    }
                }
                TextField {
                    id: linkField
                    Layout.fillWidth: true
                    readOnly: true
                    text: Session.connectLink
                    color: Skin.textMuted
                    font.family: Skin.monoFont
                    font.pixelSize: 11
                    background: Rectangle { color: Skin.inset; radius: Skin.radius / 3 }
                    Accessible.name: "Connection link"
                }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

            // Option 2: paste a bunker:// link from the signer.
            Label {
                text: "Or paste a bunker link"
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    id: bunkerField
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    enabled: !signIn.busy
                    placeholderText: "bunker://…"
                    placeholderTextColor: Skin.textMuted
                    color: Skin.text
                    font.family: Skin.monoFont
                    font.pixelSize: 13
                    // Hide the link's secret while it sits in the field.
                    echoMode: TextInput.PasswordEchoOnEdit
                    background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                        border.width: bunkerField.activeFocus ? 2 : 1; border.color: bunkerField.activeFocus ? Skin.link : Skin.line }
                    Accessible.name: "Bunker link"
                    onAccepted: if (text.length > 0) Session.signInWithBunker(text)
                }
                Button {
                    id: bunkerButton
                    Layout.preferredHeight: 44
                    enabled: !signIn.busy && bunkerField.text.length > 0
                    text: "Connect"
                    onClicked: Session.signInWithBunker(bunkerField.text)
                    contentItem: Text { text: bunkerButton.text; color: bunkerButton.enabled ? Skin.text : Skin.textMuted
                        font.family: Skin.bodyFont; font.pixelSize: 14; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitWidth: 100; radius: Skin.pill > 0 ? 22 : 0; color: Skin.surfaceRaised
                        border.width: bunkerButton.visualFocus ? 2 : 0; border.color: Skin.link }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: Session.message.length > 0
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: Session.message
                color: Session.state === "connecting" ? Skin.textMuted : Skin.dangerText
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize
                Accessible.role: Accessible.AlertMessage
            }
        }
    }
}
