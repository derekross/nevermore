import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Shown instead of the main window when this computer has no system
// keyring: Nevermore's secrets (database key, signer connection, wallet)
// are kept in a vault locked with a passphrase you choose.
Window {
    id: unlockWindow
    width: 520
    height: 560
    minimumWidth: 420
    minimumHeight: 480
    visible: true
    title: "Nevermore"
    color: Skin.bg

    readonly property bool creating: Vault.mode === "create"
    property var mainWindow: null
    readonly property bool matches: !creating || pass.text === again.text
    readonly property bool ready: pass.text.length >= (creating ? 8 : 1) && matches && !Vault.busy

    function go() { if (ready) Vault.unlock(pass.text) }

    Connections {
        target: Vault
        function onUnlocked() {
            pass.text = ""; again.text = ""
            const main = Qt.createComponent("Main.qml")
            if (main.status === Component.Ready) {
                // Kept here: a window with no owner would be collected.
                unlockWindow.mainWindow = main.createObject(null)
                unlockWindow.visible = false
            } else {
                console.error(main.errorString())
            }
        }
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 400)
        spacing: 14

        RavenMark { Layout.alignment: Qt.AlignHCenter; size: 56; tiled: true }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: unlockWindow.creating ? "Choose a passphrase" : "Unlock Nevermore"
            textFormat: Text.PlainText
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize
            font.weight: Skin.titleWeight
        }
        Text {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 13
            text: unlockWindow.creating
                ? "This computer has no system keyring (such as gnome-keyring), where Nevermore normally keeps its secrets: the key to your local data, your signer connection and your wallet. They'll be kept in a vault locked with this passphrase instead. Nevermore can't recover it if you forget it; you'd sign in again and start with an empty local store."
                : "This computer has no system keyring, so Nevermore's secrets are in a vault locked with your passphrase."
        }
        Field {
            id: pass
            Layout.fillWidth: true
            echoMode: TextInput.Password
            placeholderText: "Passphrase"
            enabled: !Vault.busy
            focus: true
            onAccepted: unlockWindow.creating ? again.forceActiveFocus() : unlockWindow.go()
        }
        Field {
            id: again
            Layout.fillWidth: true
            visible: unlockWindow.creating
            echoMode: TextInput.Password
            placeholderText: "The same passphrase again"
            enabled: !Vault.busy
            onAccepted: unlockWindow.go()
        }
        Text {
            Layout.fillWidth: true
            visible: Vault.error.length > 0 || (unlockWindow.creating && again.text.length > 0 && !unlockWindow.matches)
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: 13
            text: Vault.error.length > 0 ? Vault.error.charAt(0).toUpperCase() + Vault.error.slice(1) + "." : "The passphrases don't match."
        }
        Button {
            id: go
            Layout.fillWidth: true
            enabled: unlockWindow.ready
            text: Vault.busy ? (unlockWindow.creating ? "Creating…" : "Unlocking…") : (unlockWindow.creating ? "Create vault" : "Unlock")
            onClicked: unlockWindow.go()
            contentItem: Text {
                textFormat: Text.PlainText; text: go.text; color: go.enabled ? Skin.onAccent : Skin.textMuted
                font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0
                color: go.enabled ? Skin.accent : Skin.inset
                border.width: go.visualFocus ? 2 : 0; border.color: Skin.link }
        }
    }
}
