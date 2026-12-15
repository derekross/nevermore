import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Shapes
import app.nevermore

// A Lightning invoice from a post or message: the amount, its note and
// expiry, and a QR code to scan with a phone wallet. Clicking the QR copies
// the invoice; ↗ opens it in a wallet app on this computer; Pay pays it from
// your connected wallet after asking. Everything shown comes from the
// invoice itself: nothing is fetched.
Rectangle {
    id: card
    property string invoice: ""
    // Who posted it, for the confirmation.
    property string from: ""

    readonly property var info: invoice.length > 0 ? (JSON.parse(Actions.readInvoice(invoice) || "null")) : null
    readonly property var wallet: JSON.parse(Actions.walletJson || "{}")
    property double now: Date.now() / 1000
    readonly property bool expired: !!info && (info.expired || now >= info.expires_at)
    readonly property bool hasAmount: !!info && info.sats !== null && info.sats !== undefined
    readonly property bool mainnet: !!info && info.network === "bitcoin"
    readonly property bool canPay: wallet.connected === true && hasAmount && !expired && mainnet

    function sats(n) { return Number(n).toLocaleString(Qt.locale(), "f", 0) + (n === 1 ? " sat" : " sats") }
    function timeLeft(secs) {
        if (secs < 90) return "less than 2 min"
        if (secs < 5400) return Math.round(secs / 60) + " min"
        if (secs < 172800) return Math.round(secs / 3600) + " h"
        return Math.round(secs / 86400) + " days"
    }
    readonly property string amountText: hasAmount ? sats(info.sats) : "Any amount"
    readonly property string expiryText: !info ? "" : expired ? "Expired" : "Expires in " + timeLeft(info.expires_at - now)

    visible: !!info
    implicitHeight: visible ? row.implicitHeight + 20 : 0
    implicitWidth: 320
    radius: Skin.radius / 2
    color: "transparent"
    border.width: 1
    border.color: Skin.line
    Accessible.role: Accessible.Grouping
    Accessible.name: "Lightning invoice, " + amountText + (expiryText ? ", " + expiryText : "")

    // Keep "Expires in …" honest while the card is on screen.
    Timer {
        running: card.visible && !!card.info && !card.expired
        interval: 30000
        repeat: true
        onTriggered: card.now = Date.now() / 1000
    }

    RowLayout {
        id: row
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 10 }
        spacing: 12

        // The QR: white behind it so phones can read it in dark skins.
        Rectangle {
            id: qrBox
            Layout.alignment: Qt.AlignTop
            Layout.preferredWidth: 164
            Layout.preferredHeight: 164
            color: "#ffffff"
            radius: Skin.radius > 0 ? 6 : 0
            opacity: card.expired ? 0.35 : 1
            border.width: qrHover.hovered || qrFocus.activeFocus ? 2 : 0
            border.color: Skin.link
            Shape {
                anchors.centerIn: parent
                width: card.info ? card.info.modules : 1
                height: width
                scale: 156 / Math.max(1, width)
                preferredRendererType: Shape.GeometryRenderer
                ShapePath {
                    fillColor: "#000000"
                    strokeWidth: -1
                    PathSvg { path: card.info ? card.info.qr : "" }
                }
            }
            HoverHandler { id: qrHover; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: card.copy() }
            ToolTip.visible: qrHover.hovered
            ToolTip.delay: 500
            ToolTip.text: "Click to copy the invoice"
            Item {
                id: qrFocus
                activeFocusOnTab: true
                Keys.onReturnPressed: card.copy()
                Keys.onSpacePressed: card.copy()
                Accessible.role: Accessible.Button
                Accessible.name: "Copy the invoice"
                Accessible.onPressAction: card.copy()
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignTop
            spacing: 4
            Text {
                textFormat: Text.PlainText
                text: "⚡ Lightning invoice" + (card.mainnet || !card.info ? "" : " (" + card.info.network + ")")
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 11
            }
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: card.amountText
                color: card.expired ? Skin.textMuted : Skin.text
                font.family: Skin.displayFont
                font.pixelSize: 22
                font.bold: true
                // Narrow cards (messages) shrink the amount rather than cut it.
                fontSizeMode: Text.HorizontalFit
                minimumPixelSize: 13
            }
            Text {
                textFormat: Text.PlainText
                visible: text.length > 0
                Layout.fillWidth: true
                text: card.info ? card.info.description : ""
                color: Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: 13
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
            }
            Text {
                textFormat: Text.PlainText
                text: card.expiryText
                color: card.expired ? Skin.dangerText : Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
            Item { Layout.fillHeight: true; Layout.preferredHeight: 2 }
            RowLayout {
                spacing: 8
                Button {
                    id: pay
                    visible: card.canPay
                    enabled: !Actions.busy
                    text: "Pay"
                    onClicked: confirm.ask("Pay " + card.amountText + "?",
                        (card.from ? "An invoice from " + card.from + ". " : "")
                        + (card.info && card.info.description ? "“" + card.info.description + "”. " : "")
                        + "Your wallet pays it now. Lightning payments can't be undone.",
                        "Pay", "", () => Actions.payInvoice(card.invoice))
                    contentItem: Text {
                        textFormat: Text.PlainText; text: pay.text; color: Skin.onAccent
                        font.family: Skin.bodyFont; font.pixelSize: 13; font.bold: true
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    }
                    background: Rectangle {
                        implicitHeight: 30; implicitWidth: 72
                        radius: Skin.pill > 0 ? 15 : 0
                        color: pay.down ? Qt.darker(Skin.accent, 1.2) : Skin.accent
                        opacity: pay.enabled ? 1 : 0.5
                        border.width: pay.visualFocus ? 2 : 0
                        border.color: Skin.link
                    }
                }
                Button {
                    id: openButton
                    visible: !card.expired
                    text: "↗"
                    Accessible.name: "Open in a wallet app"
                    ToolTip.visible: hovered
                    ToolTip.delay: 500
                    ToolTip.text: "Open in a wallet app"
                    onClicked: {
                        if (!Qt.openUrlExternally("lightning:" + card.invoice))
                            Actions.notify("No app on this computer opens Lightning invoices. Scan the QR code or copy it instead.")
                    }
                    contentItem: Text {
                        textFormat: Text.PlainText; text: openButton.text; color: Skin.text
                        font.family: Skin.bodyFont; font.pixelSize: 15
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    }
                    background: Rectangle {
                        implicitHeight: 30; implicitWidth: 36
                        radius: Skin.pill > 0 ? 15 : 0
                        color: openButton.hovered ? Skin.surfaceRaised : "transparent"
                        border.width: openButton.visualFocus ? 2 : 1
                        border.color: openButton.visualFocus ? Skin.link : Skin.line
                    }
                }
            }
        }
    }

    function copy() {
        const w = card.Window.window
        if (w && w.copyText) {
            w.copyText(card.invoice)
            Actions.notify("Invoice copied")
        }
    }

    ConfirmDialog { id: confirm; danger: false }
}
