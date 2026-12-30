import QtQuick
import QtQuick.Layouts
import app.nevermore

// The picture of your web of trust that you share: a square, always drawn at
// the same size. Nobody who is muted or reported is in it, and nobody is
// named but you.
Rectangle {
    id: picture
    property var sky: ({ ready: false })
    property var stars: []
    property real yaw: 0
    property real pitch: 0.62
    /// Show the pictures of the people who score highest.
    property bool faces: false
    readonly property int most: 12
    readonly property int faceSize: 96

    width: 2160
    height: 2160
    color: Skin.bg

    readonly property bool ranked: sky.ready === true && !!sky.rankedAt
    readonly property var shown: stars.filter(s => !s.flagged).map(s => ({
        pubkey: s.pubkey, name: s.name, picture: s.picture, shape: s.shape, trusted: s.trusted, ring: s.ring, score: s.score, followedBy: s.followedBy,
        flagged: false, glow: s.glow, x: s.x, y: s.y, z: s.z, fx: s.x, fy: s.y, fz: s.z, isNew: false }))
    /// Who gets a face: the best of those whose picture may load, leaving
    /// out any that would cover another or you.
    readonly property var chosen: {
        if (!faces || sheet.spots.length !== shown.length) return []
        const order = shown.map((s, i) => i).filter(i => shown[i].picture.startsWith("https://") && (shown[i].trusted || MediaPrefs.strangerMedia))
        order.sort((a, b) => (shown[b].score - shown[a].score) || (shown[b].followedBy - shown[a].followedBy) || (shown[b].glow - shown[a].glow))
        const out = []
        for (let k = 0; k < order.length && out.length < most; k++) {
            const q = sheet.spots[order[k]]
            const clear = (x, y, gap) => Math.max(Math.abs(q[0] - x), Math.abs(q[1] - y)) > gap
            if (clear(sheet.cx, sheet.cy, 165) && out.every(o => clear(o.x, o.y, faceSize + 14)))
                out.push({ x: q[0], y: q[1], star: shown[order[k]] })
        }
        return out
    }
    /// Pictures are still on their way.
    readonly property bool loading: {
        let n = me.loading ? 1 : 0
        for (let i = 0; i < people.count; i++) { const it = people.itemAt(i); if (it && it.loading) n++ }
        return n > 0
    }
    function count(n) { return Number(n || 0).toLocaleString(Qt.locale(), "f", 0) }

    component Words: Text { textFormat: Text.PlainText; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 40 }

    ConstellationSheet {
        id: sheet
        anchors.fill: parent
        stars: picture.shown
        rings: picture.sky.ready !== true ? [] : picture.sky.rings[2] > 0 ? [0.35, 0.675, 0.97] : [0.35, 0.675]
        yaw: picture.yaw
        // A square has room to look from higher up.
        pitch: Math.max(0.75, picture.pitch)
        cy: height * (rings.length > 2 ? 0.45 : 0.47)
        reach: width * (rings.length > 2 ? 0.395 : 0.51)
        dots: 2.1
        line: 2
    }

    Repeater {
        id: people
        model: picture.chosen
        Rectangle {
            required property var modelData
            readonly property bool loading: face.loading
            x: modelData.x - width / 2; y: modelData.y - height / 2
            width: picture.faceSize + 8; height: width
            radius: Skin.avatarRound ? width / 2 : 10
            color: modelData.star.ring === 1 ? Skin.link : Skin.textMuted
            Avatar { id: face; anchors.centerIn: parent; size: picture.faceSize; url: modelData.star.picture; name: modelData.star.name; shape: modelData.star.shape; allowed: true }
        }
    }

    Rectangle {
        x: sheet.cx - width / 2; y: sheet.cy - height / 2
        width: me.width + 16; height: width
        radius: Skin.avatarRound ? width / 2 : 16
        color: Skin.bg
        border.width: 5; border.color: Skin.accent
        Avatar {
            id: me
            anchors.centerIn: parent
            size: 190
            readonly property var who: picture.sky.me || ({})
            url: who.picture || ""; name: who.name || ""; shape: who.shape || ""; allowed: true
        }
    }

    ColumnLayout {
        x: 110; y: 96
        width: parent.width - 220
        spacing: 6
        Text {
            Layout.fillWidth: true
            textFormat: Text.PlainText; text: (picture.sky.me || ({})).name || ""; elide: Text.ElideRight
            color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 104; font.weight: Skin.titleWeight
        }
        Words { text: "Web of trust"; font.pixelSize: 52 }
    }

    RowLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        y: parent.height - 330
        spacing: 110
        Repeater {
            model: picture.sky.ready !== true ? [] : [
                { color: Skin.link, n: picture.sky.rings[0], label: "I follow" },
                { color: Skin.text, n: picture.sky.rings[1], label: "they follow" },
                { color: Skin.textMuted, n: picture.sky.rings[2], label: "further out" }
            ].filter(r => r.n > 0)
            ColumnLayout {
                required property var modelData
                spacing: 0
                Text { Layout.alignment: Qt.AlignHCenter; textFormat: Text.PlainText; text: picture.count(modelData.n); color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 80; font.weight: Skin.titleWeight }
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    spacing: 16
                    Rectangle { Layout.preferredWidth: 20; Layout.preferredHeight: 20; radius: 10; color: modelData.color }
                    Words { text: modelData.label }
                }
            }
        }
    }

    RowLayout {
        x: 110; y: parent.height - 130
        width: parent.width - 220
        spacing: 18
        RavenMark { size: 56 }
        Words { text: "Nevermore" + (picture.ranked ? "  ·  ranked by TrustR" : ""); color: Skin.text }
        Item { Layout.fillWidth: true }
        // The ranking's day, or today for a web made from your own follows.
        Words { text: (picture.ranked ? new Date(picture.sky.rankedAt * 1000) : new Date()).toLocaleDateString(Qt.locale(), Locale.LongFormat) }
    }
}
