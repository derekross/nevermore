import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtCore
import app.nevermore

// Your web of trust, filling the window: you in the middle, the people you
// follow around you, the people they follow around them. Drag to turn it,
// scroll to zoom, click someone to see who you follow that follows them.
Popup {
    id: view
    signal openProfile(string hex)

    parent: Overlay.overlay
    x: 0; y: 0
    width: parent ? parent.width : 800
    height: parent ? parent.height : 600
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    background: Rectangle { color: Skin.bg }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: view.still ? 0 : 160 } }
    exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: view.still ? 0 : 110 } }

    Constellation { id: web; onSkyChanged: view.take() }
    onOpened: { yaw = 0.4; pitch = 0.62; zoom = 1; listed = false; web.open(); stage.forceActiveFocus() }
    onClosed: { finder.text = ""; hovered = -1; picked = ""; web.close() }

    readonly property var trustr: Actions.trustrJson.length > 0 ? JSON.parse(Actions.trustrJson) : ({})
    readonly property var person: web.personJson.length > 0 ? JSON.parse(web.personJson) : null
    readonly property var found: web.foundJson.length > 0 ? JSON.parse(web.foundJson) : []

    /// The system asks for less motion (Qt 6.10 and later say so).
    readonly property bool still: {
        const a = Application.styleHints.accessibility
        return !!a && a.motionPreference === 1
    }
    property Settings prefs: Settings { category: "constellation"; property bool spin: true }

    property real yaw: 0.4
    property real pitch: 0.62
    property real zoom: 1
    /// What's drawn: the picture as it came, each star with where it glides from.
    property var sky: ({ ready: false, stars: [] })
    property var stars: []
    property var leaving: []
    property real glide: 1
    /// Where each star was last drawn: [x, y, size], in the order of `stars`.
    property var spots: []
    property int hovered: -1
    property string picked: ""
    property bool listed: false
    readonly property var pickedStar: { for (let i = 0; i < stars.length; i++) if (stars[i].pubkey === picked) return stars[i]; return null }
    readonly property bool spinning: prefs.spin && !still && hovered < 0 && picked.length === 0 && !turning.pressed && !finder.activeFocus && !listed

    function count(n) { return Number(n || 0).toLocaleString(Qt.locale(), "f", 0) }
    function ringName(s) {
        return s.ring === 1 ? "You follow them" : s.ring === 2 ? "Followed by people you follow" : "Further out"
    }
    function about(s) {
        return (s.score >= 0 ? "Score " + s.score + "  ·  " : "") + ringName(s)
    }

    /// A new picture: everyone glides from where they were to where they are.
    function take() {
        const next = web.skyJson.length > 0 ? JSON.parse(web.skyJson) : { ready: false, stars: [] }
        const old = {}
        const t = eased()
        stars.forEach(s => { old[s.pubkey] = { x: s.fx + (s.x - s.fx) * t, y: s.fy + (s.y - s.fy) * t, z: s.fz + (s.z - s.fz) * t, star: s } })
        const first = stars.length === 0
        let moved = false
        next.stars.forEach(s => {
            const o = old[s.pubkey]
            // Newcomers come out from the middle the first time, and fade in after that.
            s.fx = o ? o.x : first ? 0 : s.x; s.fy = o ? o.y : first ? 0 : s.y; s.fz = o ? o.z : first ? 0 : s.z
            s.isNew = !o
            if (!o || Math.abs(s.fx - s.x) + Math.abs(s.fy - s.y) + Math.abs(s.fz - s.z) > 0.0001) moved = true
            delete old[s.pubkey]
        })
        leaving = Object.keys(old).map(k => { const o = old[k]; const s = o.star; s.x = s.fx = o.x; s.y = s.fy = o.y; s.z = s.fz = o.z; return s })
        if (leaving.length > 0) moved = true
        hovered = -1
        sky = next
        stars = next.stars
        glide = moved && !still ? 0 : 1
        sheet.requestPaint()
    }
    function eased() { const u = 1 - glide; return 1 - u * u * u }

    function pick(hex) {
        picked = hex
        web.select(hex)
        sheet.requestPaint()
    }
    function turn(dx, dy) { yaw += dx; pitch = Math.max(-1.4, Math.min(1.4, pitch + dy)) }
    function zoomBy(f) { zoom = Math.max(0.5, Math.min(6, zoom * f)) }
    onYawChanged: sheet.requestPaint()
    onPitchChanged: sheet.requestPaint()
    onZoomChanged: sheet.requestPaint()
    onHoveredChanged: sheet.requestPaint()
    onPersonChanged: sheet.requestPaint()

    // Test hook (--pick=<n>): select the n-th star.
    function testPick(n) { pickTimer.n = n; pickTimer.start() }
    Timer { id: pickTimer; property int n: 0; interval: 7000; onTriggered: { if (view.stars.length > n) view.pick(view.stars[n].pubkey) } }

    // At most about 60 pictures a second, however fast the screen is.
    FrameAnimation {
        property real owed: 0
        running: view.opened && (view.spinning || view.glide < 1)
        onTriggered: {
            owed += Math.min(frameTime, 0.1)
            if (owed < 0.0155) return
            if (view.glide < 1) { view.glide = Math.min(1, view.glide + owed / 1.4); if (view.glide >= 1) view.leaving = []; sheet.requestPaint() }
            if (view.spinning) view.yaw += owed * 0.06
            owed = 0
        }
    }

    component SmallButton: Button {
        id: b
        property bool on: false
        contentItem: Text {
            textFormat: Text.PlainText; text: b.text; color: b.on ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        background: Rectangle { implicitHeight: 34; implicitWidth: 84; radius: Skin.pill > 0 ? 17 : 0; color: b.on ? Skin.accent : b.hovered ? Skin.surfaceRaised : "transparent"
            border.width: b.visualFocus ? 2 : 1; border.color: b.visualFocus ? Skin.link : Skin.line }
    }
    component Quiet: Text {
        textFormat: Text.PlainText; wrapMode: Text.Wrap; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
    component Panel: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.line
    }

    contentItem: FocusScope {
        id: stage
        focus: true
        readonly property real side: sidePanel.visible ? sidePanel.width + 24 : 0
        readonly property real cx: (width - side) / 2
        readonly property real cy: height * 0.46
        readonly property real reach: Math.min((width - side) * 0.44, height * 0.56) * (view.sky.ready && view.sky.rings[2] > 0 ? 1 : 1.22) * view.zoom
        onCxChanged: sheet.requestPaint()
        onReachChanged: sheet.requestPaint()

        Keys.onLeftPressed: view.turn(-0.12, 0)
        Keys.onRightPressed: view.turn(0.12, 0)
        Keys.onUpPressed: view.turn(0, -0.08)
        Keys.onDownPressed: view.turn(0, 0.08)
        Keys.onPressed: (e) => {
            if (e.key === Qt.Key_Plus || e.key === Qt.Key_Equal) { view.zoomBy(1.15); e.accepted = true }
            else if (e.key === Qt.Key_Minus) { view.zoomBy(1 / 1.15); e.accepted = true }
        }

        Canvas {
            id: sheet
            anchors.fill: parent
            Accessible.ignored: true
            onPaint: {
                const c = getContext("2d")
                c.clearRect(0, 0, width, height)
                const cos = Math.cos(view.yaw), sin = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch)
                const cx = stage.cx, cy = stage.cy, reach = stage.reach, t = view.eased()
                // Where a place in the web falls on the screen, and how near it is.
                function at(x, y, z) {
                    const a = x * cos - z * sin, b = x * sin + z * cos
                    const h = y * cp + b * sp, d = b * cp - y * sp
                    const near = 3.2 / (3.2 + d)
                    return [cx + a * reach * near, cy - h * reach * near, near]
                }
                const mine = String(Skin.link), theirs = String(Skin.text), far = String(Skin.textMuted), bad = String(Skin.warn)

                // The rings, as faint circles.
                c.lineWidth = 1
                c.strokeStyle = far
                c.globalAlpha = 0.18
                const rings = view.sky.ready ? [0.35, 0.675].concat(view.sky.rings[2] > 0 ? [0.97] : []) : []
                rings.forEach(r => {
                    c.beginPath()
                    for (let i = 0; i <= 90; i++) {
                        const q = at(r * Math.cos(i / 90 * 2 * Math.PI), 0, r * Math.sin(i / 90 * 2 * Math.PI))
                        if (i === 0) c.moveTo(q[0], q[1]); else c.lineTo(q[0], q[1])
                    }
                    c.stroke()
                })

                const spots = [], order = [], index = {}
                const size = Math.sqrt(view.zoom) * Math.max(0.65, Math.min(1.8, Math.min(width, height * 1.5) / 1300))
                view.stars.forEach((s, i) => {
                    const q = at(s.fx + (s.x - s.fx) * t, s.fy + (s.y - s.fy) * t, s.fz + (s.z - s.fz) * t)
                    spots.push([q[0], q[1], (2 + 5.5 * s.glow * s.glow) * q[2] * size, q[2]])
                    order.push(i)
                    index[s.pubkey] = i
                })
                view.spots = spots

                // Someone selected: lines to the people you follow who follow
                // them, and from those to you.
                const linked = {}
                const star = view.picked in index ? index[view.picked] : -1
                if (star >= 0) {
                    linked[star] = true
                    const p = spots[star], me = at(0, 0, 0)
                    c.strokeStyle = String(Skin.accent)
                    const person = view.person && view.person.pubkey === view.picked ? view.person : null
                    const via = person ? person.followers.filter(k => k in index).map(k => index[k]) : []
                    via.forEach(i => {
                        linked[i] = true
                        c.globalAlpha = 0.5
                        c.beginPath(); c.moveTo(p[0], p[1]); c.lineTo(spots[i][0], spots[i][1]); c.stroke()
                        c.globalAlpha = 0.2
                        c.beginPath(); c.moveTo(spots[i][0], spots[i][1]); c.lineTo(me[0], me[1]); c.stroke()
                    })
                    if (view.stars[star].ring === 1) {
                        c.globalAlpha = 0.9
                        c.beginPath(); c.moveTo(p[0], p[1]); c.lineTo(me[0], me[1]); c.stroke()
                    }
                }

                // The furthest first, so the nearer ones are on top.
                order.sort((a, b) => spots[a][3] - spots[b][3])
                order.forEach(i => {
                    const s = view.stars[i], q = spots[i]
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
                    if (i === star || i === view.hovered) {
                        c.globalAlpha = 1
                        c.strokeStyle = theirs
                        c.beginPath(); c.arc(q[0], q[1], q[2] + 4, 0, 2 * Math.PI); c.stroke()
                    }
                })
                view.leaving.forEach(s => {
                    const q = at(s.x, s.y, s.z)
                    c.globalAlpha = 0.6 * (1 - t)
                    c.fillStyle = far
                    c.beginPath(); c.arc(q[0], q[1], 2 * q[2], 0, 2 * Math.PI); c.fill()
                })
                c.globalAlpha = 1
            }
        }

        MouseArea {
            id: turning
            anchors.fill: parent
            hoverEnabled: true
            property real lastX: 0
            property real lastY: 0
            property bool dragged: false
            cursorShape: pressed && dragged ? Qt.ClosedHandCursor : view.hovered >= 0 ? Qt.PointingHandCursor : Qt.ArrowCursor
            /// The star under the pointer: the nearest within a few pixels.
            function under(x, y) {
                let best = -1, how = 1e9
                view.spots.forEach((q, i) => {
                    const d = Math.hypot(q[0] - x, q[1] - y) - q[2]
                    if (d < 9 && d < how) { how = d; best = i }
                })
                return best
            }
            onPressed: (m) => { stage.forceActiveFocus(); lastX = m.x; lastY = m.y; dragged = false }
            onPositionChanged: (m) => {
                if (!pressed) { view.hovered = under(m.x, m.y); return }
                if (!dragged && Math.abs(m.x - lastX) + Math.abs(m.y - lastY) < 5) return
                dragged = true
                view.hovered = -1
                view.turn((m.x - lastX) * 0.006, (m.y - lastY) * 0.005)
                lastX = m.x; lastY = m.y
            }
            onExited: view.hovered = -1
            onClicked: (m) => { if (dragged) return; const i = under(m.x, m.y); view.pick(i >= 0 ? view.stars[i].pubkey : "") }
            onWheel: (w) => view.zoomBy(Math.pow(1.0015, w.angleDelta.y))
        }

        // You.
        Rectangle {
            visible: view.sky.ready
            x: stage.cx - width / 2; y: stage.cy - height / 2
            width: my.width + 6; height: width; radius: Skin.avatarRound ? width / 2 : 4
            color: Skin.bg
            border.width: 1; border.color: Skin.accent
            Avatar {
                id: my
                anchors.centerIn: parent
                size: 44
                readonly property var me: view.sky.me || ({})
                url: me.picture || ""; name: me.name || ""; shape: me.shape || ""; allowed: true
            }
        }

        // Who is under the pointer.
        Panel {
            id: tip
            readonly property var star: view.hovered >= 0 ? view.stars[view.hovered] : null
            readonly property var spot: view.hovered >= 0 ? view.spots[view.hovered] : null
            visible: !!star && !!spot
            x: spot ? Math.max(8, Math.min(stage.width - width - 8, spot[0] + 14)) : 0
            y: spot ? Math.max(8, Math.min(stage.height - height - 8, spot[1] - height - 10)) : 0
            width: tipText.implicitWidth + 24
            height: tipText.implicitHeight + 16
            radius: Math.min(Skin.radius, 12)
            Column {
                id: tipText
                anchors.centerIn: parent
                Text { textFormat: Text.PlainText; text: tip.star ? tip.star.name : ""; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    width: Math.min(implicitWidth, 300); elide: Text.ElideRight }
                Quiet { text: tip.star ? view.about(tip.star) : ""; font.pixelSize: 12 }
            }
        }

        // The title and how many people are in each ring.
        ColumnLayout {
            x: 28; y: 22
            width: 300
            spacing: 6
            Text { textFormat: Text.PlainText; text: "Your web of trust"; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: Skin.titleSize; font.weight: Skin.titleWeight; Accessible.role: Accessible.Heading }
            Repeater {
                model: !view.sky.ready ? [] : [
                    { color: Skin.link, n: view.sky.rings[0], label: "you follow" },
                    { color: Skin.text, n: view.sky.rings[1], label: "they follow" },
                    { color: Skin.textMuted, n: view.sky.rings[2], label: "further out" },
                    { color: Skin.warn, n: view.sky.flagged, label: "muted or reported" }
                ].filter(r => r.n > 0)
                RowLayout {
                    required property var modelData
                    spacing: 9
                    Rectangle { Layout.preferredWidth: 8; Layout.preferredHeight: 8; radius: 4; color: modelData.color }
                    Quiet { text: view.count(modelData.n) + " " + modelData.label; color: Skin.text }
                }
            }
            Quiet {
                Layout.topMargin: 4
                visible: view.sky.ready && view.stars.length > 0
                readonly property int total: view.sky.ready ? view.sky.rings[0] + view.sky.rings[1] + view.sky.rings[2] + view.sky.flagged : 0
                text: total > view.stars.length ? "Showing " + view.count(view.stars.length) + " of them." : ""
                font.pixelSize: 12
            }
        }

        // Nothing to draw yet.
        Quiet {
            visible: !view.sky.ready || view.stars.length === 0
            x: stage.cx - width / 2
            y: stage.cy + 50
            horizontalAlignment: Text.AlignHCenter
            font.pixelSize: 15
            text: view.sky.ready ? "Follow some people, and they'll appear around you." : "Loading your network…"
        }

        RowLayout {
            anchors.right: parent.right; anchors.top: parent.top
            anchors.rightMargin: 24; anchors.topMargin: 20
            spacing: 8
            TextField {
                id: finder
                Layout.preferredWidth: 220
                Layout.preferredHeight: 34
                leftPadding: 12
                placeholderText: "Find someone"
                placeholderTextColor: Skin.textMuted
                color: Skin.text
                font.family: Skin.bodyFont; font.pixelSize: 13
                Accessible.name: "Find someone"
                background: Rectangle { color: Skin.surface; radius: Skin.pill > 0 ? 17 : 0; border.width: finder.activeFocus ? 2 : 1; border.color: finder.activeFocus ? Skin.link : Skin.line }
                onTextEdited: findSoon.restart()
                onAccepted: if (view.found.length > 0) choose(view.found[0].pubkey)
                function choose(hex) { text = ""; web.find(""); view.listed = false; view.pick(hex); stage.forceActiveFocus() }
                Timer { id: findSoon; interval: 200; onTriggered: { finder.asked = finder.text.trim(); web.find(finder.asked) } }
                property string asked: ""
            }
            SmallButton { text: "List"; on: view.listed; Accessible.checkable: true; Accessible.checked: on
                onClicked: { view.listed = !view.listed; if (view.listed) view.pick("") } }
            SmallButton { visible: !view.still; text: view.prefs.spin ? "Stop turning" : "Turn slowly"; implicitWidth: 110; onClicked: view.prefs.spin = !view.prefs.spin }
            IconButton { iconPath: Icons.close; label: "Close"; onClicked: view.close() }
        }

        // Who was found.
        Panel {
            visible: finder.text.trim().length > 0 && finder.asked.length > 0
            anchors.right: parent.right; anchors.rightMargin: 24
            y: 62; z: 2
            width: 330
            height: foundRows.implicitHeight + 12
            Column {
                id: foundRows
                x: 1; y: 6
                width: parent.width - 2
                Quiet { visible: view.found.length === 0; leftPadding: 14; topPadding: 6; bottomPadding: 6; text: "Nobody by that name in your web." }
                Repeater {
                    model: view.found
                    ItemDelegate {
                        required property var modelData
                        width: foundRows.width
                        height: 38
                        text: modelData.name
                        onClicked: finder.choose(modelData.pubkey)
                        contentItem: Text { textFormat: Text.PlainText; text: modelData.name + (modelData.nip05 ? "  ·  " + modelData.nip05 : ""); elide: Text.ElideRight; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13; leftPadding: 4; verticalAlignment: Text.AlignVCenter }
                        background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
                    }
                }
            }
        }

        // The person you clicked, or the list of everyone drawn.
        Panel {
            id: sidePanel
            visible: view.picked.length > 0 || view.listed
            anchors.right: parent.right; anchors.rightMargin: 24
            y: 74
            width: 300
            height: view.picked.length > 0 ? card.implicitHeight + 36 : parent.height - y - 24

            ColumnLayout {
                id: card
                visible: view.picked.length > 0
                x: 18; y: 18
                width: parent.width - 36
                spacing: 10
                readonly property var star: view.pickedStar || ({})
                readonly property var info: view.person && view.person.pubkey === view.picked ? view.person : null
                RowLayout {
                    spacing: 12
                    Avatar { size: 48; url: card.star.picture || ""; name: card.star.name || ""; shape: card.star.shape || ""; allowed: card.star.trusted === true || MediaPrefs.strangerMedia }
                    ColumnLayout {
                        spacing: 2
                        Text { Layout.fillWidth: true; textFormat: Text.PlainText; text: card.star.name || ""; elide: Text.ElideRight; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 16; font.weight: Font.DemiBold }
                        Quiet { Layout.fillWidth: true; visible: card.star.score >= 0; text: "Score " + card.star.score }
                    }
                }
                Quiet {
                    Layout.fillWidth: true
                    text: {
                        if (!card.info) return "Looking…"
                        const n = card.info.followers.length, names = card.info.names
                        const you = card.info.ring === 1 ? "You follow them. " : ""
                        if (n === 0) return you + (card.info.ring === 1 ? "Nobody else you follow does." : "Nobody you follow follows them.")
                        const shown = names.slice(0, 3)
                        const rest = n - shown.length
                        return you + "Followed by " + (rest > 0 ? shown.join(", ") + " and " + view.count(rest) + (rest === 1 ? " other" : " others") + " you follow."
                            : shown.length > 1 ? shown.slice(0, -1).join(", ") + " and " + shown[shown.length - 1] + "." : shown[0] + ".")
                    }
                }
                Quiet {
                    Layout.fillWidth: true
                    visible: !!card.info && (card.info.muted || card.info.flaggedBy > 0)
                    color: Skin.warn
                    text: !card.info ? "" : card.info.muted ? "You muted them."
                        : "Muted or reported by " + view.count(card.info.flaggedBy) + (card.info.flaggedBy === 1 ? " person" : " people") + " you follow."
                }
                RowLayout {
                    spacing: 8
                    SmallButton { text: "Open profile"; implicitWidth: 110; onClicked: { const hex = view.picked; view.close(); view.openProfile(hex) } }
                    SmallButton { text: "Done"; onClicked: view.pick("") }
                }
            }

            ListView {
                visible: view.listed && view.picked.length === 0
                anchors.fill: parent
                anchors.margins: 6
                clip: true
                ScrollBar.vertical: ScrollBar {}
                Accessible.role: Accessible.List
                Accessible.name: "People in your web of trust"
                model: visible ? view.stars.slice().sort((a, b) => (a.flagged - b.flagged) || (a.ring - b.ring) || (b.score - a.score) || (b.followedBy - a.followedBy)) : []
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width
                    height: 46
                    text: modelData.name + ", " + view.about(modelData) + (modelData.flagged ? ", muted or reported" : "")
                    onClicked: view.pick(modelData.pubkey)
                    contentItem: Column {
                        Text { width: parent.width; textFormat: Text.PlainText; text: modelData.name; elide: Text.ElideRight; color: modelData.flagged ? Skin.warn : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13 }
                        Quiet { width: parent.width; text: view.about(modelData); elide: Text.ElideRight; wrapMode: Text.NoWrap; font.pixelSize: 11 }
                    }
                    background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
                }
            }
        }

        // TrustR: how a refresh is going, or an offer to use it.
        ColumnLayout {
            x: 28
            anchors.bottom: parent.bottom; anchors.bottomMargin: 24
            width: Math.min(460, parent.width - stage.side - 56)
            spacing: 8
            Quiet {
                Layout.fillWidth: true
                visible: view.trustr.working === true
                color: Skin.text
                text: (view.trustr.step || "Working") + "…"
            }
            Quiet { Layout.fillWidth: true; visible: (view.trustr.error || "").length > 0 && view.trustr.working !== true; color: Skin.dangerText; text: view.trustr.error || "" }
            Quiet {
                Layout.fillWidth: true
                visible: view.trustr.working !== true
                text: view.trustr.on === true ? "Ranked by TrustR on " + new Date((view.trustr.at || 0) * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat) + "."
                    : "This is from your own follows. TrustR can rank people beyond them. Your request and ranking are public."
            }
            SmallButton {
                visible: view.trustr.working !== true && view.trustr.waiting !== true
                text: view.trustr.on === true ? "Refresh now" : "Use TrustR"
                implicitWidth: 110
                onClicked: Actions.askTrustr()
            }
        }
    }
}
