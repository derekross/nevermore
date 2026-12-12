import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Zap a person or a note from your connected wallet (NIP-57 via NWC).
// A second step appears for large zaps and for compromised accounts.
Popup {
    id: dialog
    property string pubkey: ""
    property string eventId: ""
    property string personName: ""
    property int sats: 0
    property string warning: ""
    /// The note's zap split for the current amount: [{name, sats}], or [].
    property var split: []
    onSatsChanged: if (eventId.length > 0) Actions.checkZapSplit(pubkey, eventId, sats)
    readonly property var wallet: JSON.parse(Actions.walletJson || "{}")

    function openFor(pk, id, name) {
        pubkey = pk; eventId = id || ""; personName = name || "them"; warning = ""; split = []
        const amounts = wallet.amounts || [21, 100, 500, 1000, 5000]
        sats = amounts[1] || 100
        note.text = ""
        custom.text = ""
        Actions.refreshWallet()
        if (eventId.length > 0) Actions.checkZapSplit(pubkey, eventId, sats)
        open()
    }

    Connections {
        target: Actions
        function onZapSplit(id, amount, json) {
            if (id === dialog.eventId && amount === dialog.sats) dialog.split = JSON.parse(json)
        }
        function onZapNeedsConfirmation(pk, id, amount, message, reason) {
            if (pk !== dialog.pubkey) return
            dialog.sats = amount
            dialog.warning = reason
            dialog.open()
        }
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(480, parent.width - 48)
    modal: true
    focus: true
    padding: 20
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: dialog.warning.length > 0 ? Skin.danger : Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            Layout.fillWidth: true
            text: dialog.warning.length > 0 ? "Zap " + dialog.sats + " sats anyway?" : "Zap " + dialog.personName
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: dialog.warning.length > 0
            wrapMode: Text.Wrap
            text: dialog.warning
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        // A note with zap tags: who gets what (NIP-57 appendix G).
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: dialog.split.length > 0
            wrapMode: Text.Wrap
            text: "Split as the note asks: " + dialog.split.map(p => p.name + " " + p.sats).join(", ") + " sats"
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: dialog.wallet.connected !== true
            wrapMode: Text.Wrap
            text: "Connect a wallet in Settings › Wallet to zap."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Flow {
            Layout.fillWidth: true
            visible: dialog.warning.length === 0
            spacing: 8
            Repeater {
                model: dialog.wallet.amounts || [21, 100, 500, 1000, 5000]
                Button {
                    id: amountButton
                    required property int modelData
                    readonly property bool chosen: dialog.sats === modelData && custom.text.length === 0
                    text: "⚡ " + modelData
                    onClicked: { custom.text = ""; dialog.sats = modelData }
                    contentItem: Text {
                        textFormat: Text.PlainText; text: amountButton.text; color: amountButton.chosen ? Skin.onAccent : Skin.text
                        font.family: Skin.bodyFont; font.pixelSize: 14
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitHeight: 36; implicitWidth: amountButton.contentItem.implicitWidth + 24
                        radius: Skin.pill > 0 ? 18 : 0; color: amountButton.chosen ? Skin.accent : "transparent"
                        border.width: amountButton.visualFocus ? 2 : 1; border.color: amountButton.visualFocus ? Skin.link : Skin.line }
                }
            }
        }
        TextField {
            id: custom
            Layout.fillWidth: true
            visible: dialog.warning.length === 0
            placeholderText: "Other amount (sats)"
            placeholderTextColor: Skin.textMuted
            validator: IntValidator { bottom: 1; top: 100000000 }
            inputMethodHints: Qt.ImhDigitsOnly
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 14
            onTextChanged: if (text.length > 0) dialog.sats = parseInt(text)
            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                border.width: custom.activeFocus ? 2 : 1; border.color: custom.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Other amount in sats"
        }
        TextField {
            id: note
            Layout.fillWidth: true
            visible: dialog.warning.length === 0
            placeholderText: "Message (optional, public)"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 14
            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                border.width: note.activeFocus ? 2 : 1; border.color: note.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Zap message"
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: dialog.wallet.connected === true
            text: "Limit " + dialog.wallet.max + " sats per zap · " + dialog.wallet.spentToday + " of " + dialog.wallet.daily + " spent today"
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 12
        }
        RowLayout {
            Item { Layout.fillWidth: true }
            Button {
                id: cancelZap
                text: "Cancel"
                onClicked: dialog.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelZap.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancelZap.visualFocus ? 2 : 1; border.color: cancelZap.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: sendZap
                enabled: dialog.wallet.connected === true && dialog.sats > 0 && !Actions.busy
                text: dialog.warning.length > 0 ? "Zap anyway" : "Zap " + dialog.sats + " sats"
                onClicked: {
                    Actions.zap(dialog.pubkey, dialog.eventId, dialog.sats, note.text, dialog.warning.length > 0)
                    dialog.close()
                }
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendZap.text; color: sendZap.enabled ? Skin.onAccent : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 120; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0
                    color: !sendZap.enabled ? Skin.surfaceRaised : dialog.warning.length > 0 ? Skin.danger : Skin.accent
                    border.width: sendZap.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
