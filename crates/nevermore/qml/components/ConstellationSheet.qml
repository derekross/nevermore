import QtQuick
import app.nevermore

// The web of trust, drawn: rings, people as dots, and lines for someone
// selected. The window (ConstellationView) and the picture you share
// (ConstellationPicture) both draw with this.
Canvas {
    id: sheet
    /// People, as `Constellation.skyJson` lists them, each with where it
    /// glides from (fx, fy, fz) and whether it's new.
    property var stars: []
    /// People on their way out.
    property var leaving: []
    /// How far the glide has come, 0–1.
    property real settled: 1
    /// The rings to draw, by radius.
    property var rings: []
    property real yaw: 0
    property real pitch: 0
    property real cx: width / 2
    property real cy: height / 2
    /// How many pixels the furthest ring is from the middle.
    property real reach: 300
    /// How big the dots are.
    property real dots: 1
    property real line: 1
    property int hovered: -1
    property string picked: ""
    property var person: null
    /// Where each star was drawn: [x, y, radius, nearness], in the order of `stars`.
    property var spots: []
    Accessible.ignored: true

    onStarsChanged: requestPaint()
    onSettledChanged: requestPaint()
    onYawChanged: requestPaint()
    onPitchChanged: requestPaint()
    onCxChanged: requestPaint()
    onCyChanged: requestPaint()
    onReachChanged: requestPaint()
    onHoveredChanged: requestPaint()
    onPickedChanged: requestPaint()
    onPersonChanged: requestPaint()

    onPaint: {
        const c = getContext("2d")
        c.clearRect(0, 0, width, height)
        const cos = Math.cos(sheet.yaw), sin = Math.sin(sheet.yaw), cp = Math.cos(sheet.pitch), sp = Math.sin(sheet.pitch)
        const cx = sheet.cx, cy = sheet.cy, reach = sheet.reach, t = sheet.settled
        // Where a place in the web falls on the screen, and how near it is.
        function at(x, y, z) {
            const a = x * cos - z * sin, b = x * sin + z * cos
            const h = y * cp + b * sp, d = b * cp - y * sp
            const near = 3.2 / (3.2 + d)
            return [cx + a * reach * near, cy - h * reach * near, near]
        }
        const mine = String(Skin.link), theirs = String(Skin.text), far = String(Skin.textMuted), bad = String(Skin.warn)

        // The rings, as faint circles.
        c.lineWidth = sheet.line
        c.strokeStyle = far
        c.globalAlpha = 0.18
        const rings = sheet.rings
        rings.forEach(r => {
            c.beginPath()
            for (let i = 0; i <= 90; i++) {
                const q = at(r * Math.cos(i / 90 * 2 * Math.PI), 0, r * Math.sin(i / 90 * 2 * Math.PI))
                if (i === 0) c.moveTo(q[0], q[1]); else c.lineTo(q[0], q[1])
            }
            c.stroke()
        })

        const spots = [], order = [], index = {}
        const size = sheet.dots
        sheet.stars.forEach((s, i) => {
            const q = at(s.fx + (s.x - s.fx) * t, s.fy + (s.y - s.fy) * t, s.fz + (s.z - s.fz) * t)
            spots.push([q[0], q[1], (2 + 5.5 * s.glow * s.glow) * q[2] * size, q[2]])
            order.push(i)
            index[s.pubkey] = i
        })
        sheet.spots = spots

        // Someone selected: lines to the people you follow who follow
        // them, and from those to you.
        const linked = {}
        const star = sheet.picked in index ? index[sheet.picked] : -1
        if (star >= 0) {
            linked[star] = true
            const p = spots[star], me = at(0, 0, 0)
            c.strokeStyle = String(Skin.accent)
            const person = sheet.person && sheet.person.pubkey === sheet.picked ? sheet.person : null
            const via = person ? person.followers.filter(k => k in index).map(k => index[k]) : []
            via.forEach(i => {
                linked[i] = true
                c.globalAlpha = 0.5
                c.beginPath(); c.moveTo(p[0], p[1]); c.lineTo(spots[i][0], spots[i][1]); c.stroke()
                c.globalAlpha = 0.2
                c.beginPath(); c.moveTo(spots[i][0], spots[i][1]); c.lineTo(me[0], me[1]); c.stroke()
            })
            if (sheet.stars[star].ring === 1) {
                c.globalAlpha = 0.9
                c.beginPath(); c.moveTo(p[0], p[1]); c.lineTo(me[0], me[1]); c.stroke()
            }
        }

        // The furthest first, so the nearer ones are on top.
        order.sort((a, b) => spots[a][3] - spots[b][3])
        order.forEach(i => {
            const s = sheet.stars[i], q = spots[i]
            let a = (0.45 + 0.55 * s.glow) * Math.max(0.5, Math.min(1, (q[3] - 0.45) * 1.7))
            if (s.isNew) a *= t
            if (star >= 0) a = linked[i] ? 1 : a * 0.3
            c.fillStyle = s.flagged ? bad : s.ring === 1 ? mine : s.ring === 2 ? theirs : far
            if (s.glow > 0.6 || i === star) {
                c.globalAlpha = a * 0.13
                c.beginPath(); c.arc(q[0], q[1], q[2] * 2.6, 0, 2 * Math.PI); c.fill()
            }
            c.globalAlpha = a
            c.beginPath(); c.arc(q[0], q[1], q[2], 0, 2 * Math.PI); c.fill()
            if (i === star || i === sheet.hovered) {
                c.globalAlpha = 1
                c.strokeStyle = theirs
                c.beginPath(); c.arc(q[0], q[1], q[2] + 4, 0, 2 * Math.PI); c.stroke()
            }
        })
        sheet.leaving.forEach(s => {
            const q = at(s.x, s.y, s.z)
            c.globalAlpha = 0.6 * (1 - t)
            c.fillStyle = far
            c.beginPath(); c.arc(q[0], q[1], 2 * q[2], 0, 2 * Math.PI); c.fill()
        })
        c.globalAlpha = 1
    }
}
