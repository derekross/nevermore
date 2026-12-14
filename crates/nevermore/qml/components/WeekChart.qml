import QtQuick
import QtQuick.Layouts
import app.nevermore

// Your week, day by day: a line per count with a dot for each day, oldest
// on the left, today on the right. Hover (or tap) a day for its numbers.
ColumnLayout {
    id: chart
    // Seven days, oldest first: { notes, replies, reactions, reposts, zaps, sats }.
    property var days: []
    // [{ key, label, color }]; keys listed in `hidden` aren't drawn.
    property var series: []
    property var hidden: []
    property int picked: -1

    readonly property var shown: series.filter(s => hidden.indexOf(s.key) < 0)
    readonly property int peak: {
        let m = 0
        for (const d of days) for (const s of shown) m = Math.max(m, d[s.key] || 0)
        return m
    }
    readonly property int focusDay: picked >= 0 ? picked : days.length - 1

    function dayDate(i) {
        const d = new Date()
        d.setDate(d.getDate() - (days.length - 1 - i))
        return d
    }

    spacing: 4
    Accessible.role: Accessible.Chart
    Accessible.name: "Your week, day by day"

    Canvas {
        id: plot
        Layout.fillWidth: true
        Layout.preferredHeight: 110
        readonly property real padX: 8
        readonly property real padTop: 8
        readonly property real padBottom: 4
        function xAt(i) { return padX + (chart.days.length > 1 ? i * (width - 2 * padX) / (chart.days.length - 1) : (width - 2 * padX) / 2) }
        function yAt(v) { return padTop + (height - padTop - padBottom) * (1 - (chart.peak > 0 ? v / chart.peak : 0)) }

        onPaint: {
            const c = getContext("2d")
            c.reset()
            if (chart.days.length === 0) return
            // Baseline and the hovered day.
            c.strokeStyle = Qt.alpha(Skin.textMuted, 0.3)
            c.lineWidth = 1
            c.beginPath(); c.moveTo(padX, yAt(0) + 0.5); c.lineTo(width - padX, yAt(0) + 0.5); c.stroke()
            if (chart.picked >= 0) {
                c.strokeStyle = Qt.alpha(Skin.textMuted, 0.45)
                c.beginPath(); c.moveTo(xAt(chart.picked) + 0.5, padTop); c.lineTo(xAt(chart.picked) + 0.5, yAt(0)); c.stroke()
            }
            for (const s of chart.shown) {
                c.strokeStyle = s.color
                c.fillStyle = s.color
                c.lineWidth = 2
                c.lineJoin = "round"
                c.beginPath()
                chart.days.forEach((d, i) => i === 0 ? c.moveTo(xAt(i), yAt(d[s.key] || 0)) : c.lineTo(xAt(i), yAt(d[s.key] || 0)))
                c.stroke()
                chart.days.forEach((d, i) => {
                    c.beginPath()
                    c.arc(xAt(i), yAt(d[s.key] || 0), i === chart.focusDay ? 3.5 : 2.5, 0, Math.PI * 2)
                    c.fill()
                })
            }
        }
        Connections {
            target: chart
            function onDaysChanged() { plot.requestPaint() }
            function onShownChanged() { plot.requestPaint() }
            function onPickedChanged() { plot.requestPaint() }
        }
        Connections {
            target: Skin
            function onTChanged() { plot.requestPaint() }
            function onAccentChanged() { plot.requestPaint() }
        }
        onWidthChanged: requestPaint()

        function dayAt(x) {
            if (chart.days.length < 2) return chart.days.length - 1
            const step = (width - 2 * padX) / (chart.days.length - 1)
            return Math.max(0, Math.min(chart.days.length - 1, Math.round((x - padX) / step)))
        }
        HoverHandler {
            id: hover
            onPointChanged: if (hovered) chart.picked = plot.dayAt(point.position.x)
            onHoveredChanged: if (!hovered) chart.picked = -1
        }
        TapHandler { onTapped: (ev) => chart.picked = plot.dayAt(ev.position.x) }
    }

    // Day initials under their dots.
    Item {
        Layout.fillWidth: true
        implicitHeight: 14
        Repeater {
            model: chart.days.length
            Text {
                required property int index
                x: plot.xAt(index) - width / 2
                text: chart.dayDate(index).toLocaleDateString(Qt.locale(), "ddd").slice(0, 2)
                textFormat: Text.PlainText
                color: index === chart.focusDay ? Skin.text : Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 11
                font.weight: index === chart.focusDay ? Font.DemiBold : Font.Normal
            }
        }
    }

    // The hovered day (else today), in words.
    Text {
        Layout.fillWidth: true
        visible: chart.days.length > 0
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 12
        text: {
            const d = chart.days[chart.focusDay]
            if (!d) return ""
            const when = chart.focusDay === chart.days.length - 1 ? "Today"
                : chart.dayDate(chart.focusDay).toLocaleDateString(Qt.locale(), "dddd")
            // "posts" → "1 post"; the tiles above use the plural.
            const parts = chart.series.map(s => {
                const n = d[s.key] || 0
                return n + " " + (n === 1 ? s.label.replace(/s$/, "") : s.label)
            })
            if ((d.sats || 0) > 0) parts.push(d.sats.toLocaleString(Qt.locale(), "f", 0) + " sats")
            return when + ": " + parts.join(" · ")
        }
    }
}
