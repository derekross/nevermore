import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A post sending in the background (or one that failed). Click to open it.
// `bar`: the Omarchy workspace bar's text style instead of the rail's icon.
AbstractButton {
    id: ind
    property bool sending: false
    property bool failed: false
    property string progress: ""
    property bool bar: false
    /// 0..1 while uploading, else -1 (turning).
    property real fraction: -1

    visible: sending || failed
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    readonly property string label: failed ? "Your post didn't send. Open it to retry or discard."
        : (progress.length > 0 ? progress : "Sending your post…") + "  Open it to watch or stop."
    Accessible.name: label
    ToolTip.visible: hovered
    ToolTip.text: label
    ToolTip.delay: 300

    implicitWidth: bar ? barText.implicitWidth + 20 : 44
    implicitHeight: bar ? 28 : 44

    background: Rectangle {
        radius: ind.bar ? 0 : width / 2
        color: ind.bar ? (ind.failed ? Skin.danger : "transparent")
             : ind.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
        border.width: ind.visualFocus ? 2 : (ind.bar && !ind.failed ? 1 : 0)
        border.color: ind.visualFocus ? Skin.link : Skin.line
    }

    contentItem: Item {
        // Rail: a ring that turns while it sends (or fills as an upload goes),
        // red with "!" when it failed.
        ProgressRing {
            visible: !ind.bar
            anchors.centerIn: parent
            width: 36; height: 36
            fraction: ind.failed ? 1 : ind.fraction
            color: ind.failed ? Skin.dangerText : Skin.accent
            running: ind.sending && !ind.failed && visible
        }
        Icon {
            visible: !ind.bar && !ind.failed
            anchors.centerIn: parent
            path: Icons.compose
            color: Skin.text
        }
        Text {
            visible: !ind.bar && ind.failed
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: "!"
            color: Skin.dangerText
            font.family: Skin.bodyFont; font.pixelSize: 18; font.weight: Font.Bold
        }
        // Bar: a short status in the bar's monospace.
        Text {
            id: barText
            visible: ind.bar
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: ind.failed ? "post failed" : ind.fraction >= 0 ? "uploading " + Math.round(ind.fraction * 100) + "%" : "sending…"
            color: ind.failed ? Skin.onAccent : Skin.text
            font.family: Skin.monoFont; font.pixelSize: 12
        }
    }
}
