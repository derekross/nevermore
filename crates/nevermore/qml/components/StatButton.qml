import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// A note footer button: an icon (or emoji) and a count. `active` marks what
// you did yourself (your reaction, your repost).
AbstractButton {
    id: btn
    property string iconPath: ""
    /// Shown instead of the icon (e.g. your reaction, or the top reactions).
    property string emoji: ""
    /// Custom emoji pictures for ":code:" faces in `emoji`: {":code:": url}
    /// (only ones allowed to load).
    property var images: ({})
    readonly property var faces: {
        // Split "🔥:raven:" into "🔥" and ":raven:"; plain text stays one.
        const out = []
        const re = /:[A-Za-z0-9_-]+:/g
        let last = 0, m
        while ((m = re.exec(emoji)) !== null) {
            if (m.index > last) out.push({ text: emoji.slice(last, m.index), url: "" })
            out.push({ text: m[0], url: images[m[0]] || "" })
            last = m.index + m[0].length
        }
        if (last < emoji.length) out.push({ text: emoji.slice(last), url: "" })
        return out
    }
    property string label: ""
    property real count: 0
    property bool active: false
    property color activeColor: Skin.accent

    /// 1234 → "1.2k", 0 → "".
    function compactCount(n) {
        if (n <= 0) return ""
        if (n < 1000) return String(Math.round(n))
        if (n < 1e6) return (n < 1e4 ? (n / 1e3).toFixed(1).replace(/\.0$/, "") : Math.round(n / 1e3)) + "k"
        return (n < 1e7 ? (n / 1e6).toFixed(1).replace(/\.0$/, "") : Math.round(n / 1e6)) + "M"
    }

    implicitHeight: 30
    implicitWidth: row.implicitWidth + 16
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.name: label + (count > 0 ? ", " + Math.round(count) : "")
    ToolTip.visible: hovered && label.length > 0
    ToolTip.text: label
    ToolTip.delay: 600

    background: Rectangle {
        radius: height / 2
        color: btn.hovered ? Qt.alpha(Skin.surfaceRaised, 0.7) : "transparent"
        border.width: btn.visualFocus ? 2 : 0
        border.color: Skin.link
    }
    contentItem: Item {
        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: 5
            Icon {
                visible: btn.emoji.length === 0
                path: btn.iconPath
                size: 16
                color: btn.active ? btn.activeColor : (btn.hovered ? Skin.text : Skin.textMuted)
                strokeWidth: btn.active ? 2.2 : 1.6
            }
            Repeater {
                model: btn.faces
                Item {
                    required property var modelData
                    implicitWidth: modelData.url.length > 0 ? 16 : faceText.implicitWidth
                    implicitHeight: 16
                    Image {
                        visible: modelData.url.length > 0
                        anchors.fill: parent
                        source: modelData.url
                        sourceSize.width: 32
                        sourceSize.height: 32
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        cache: true
                    }
                    Text {
                        id: faceText
                        visible: modelData.url.length === 0
                        anchors.verticalCenter: parent.verticalCenter
                        textFormat: Text.PlainText
                        text: modelData.text
                        font.pixelSize: 14
                    }
                }
            }
            Text {
                visible: text.length > 0
                textFormat: Text.PlainText
                text: btn.compactCount(btn.count)
                color: btn.active ? btn.activeColor : Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
                font.weight: btn.active ? Font.DemiBold : Font.Normal
            }
        }
    }
}
