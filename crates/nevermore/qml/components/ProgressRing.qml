import QtQuick
import app.nevermore

// A thin ring: filled to `fraction` (0..1), or turning when it's not known (-1).
Canvas {
    id: ring
    property real fraction: -1
    property color color: Skin.accent
    property color track: Qt.alpha(Skin.textMuted, 0.25)
    property real lineWidth: 2.5
    property bool running: visible
    property real turn: 0

    implicitWidth: 36
    implicitHeight: 36
    onPaint: {
        const c = getContext("2d")
        c.reset()
        const r = Math.min(width, height) / 2 - lineWidth
        const cx = width / 2, cy = height / 2
        c.lineWidth = lineWidth
        c.lineCap = "round"
        c.strokeStyle = track
        c.beginPath(); c.arc(cx, cy, r, 0, Math.PI * 2); c.stroke()
        c.strokeStyle = color
        c.beginPath()
        if (fraction >= 0) c.arc(cx, cy, r, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * Math.max(0.02, fraction))
        else c.arc(cx, cy, r, turn, turn + Math.PI * 0.6)
        c.stroke()
    }
    NumberAnimation on turn {
        running: ring.running && ring.fraction < 0
        from: 0; to: Math.PI * 2; duration: 1100; loops: Animation.Infinite
    }
    onTurnChanged: requestPaint()
    onFractionChanged: requestPaint()
    onColorChanged: requestPaint()
    onTrackChanged: requestPaint()
    onWidthChanged: requestPaint()
}
