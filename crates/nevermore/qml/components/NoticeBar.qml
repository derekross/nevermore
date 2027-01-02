import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// Over the Notifications column: the last 24 hours by sort. One click shows
// only that sort, another shows everything again.
Item {
    id: bar
    /// The column's model.
    property var feed: null
    readonly property var n: feed && feed.noticeCounts && feed.noticeCounts.length > 0 ? JSON.parse(feed.noticeCounts) : ({})
    readonly property string chosen: n.filter || "all"
    signal picked()
    implicitHeight: row.implicitHeight + 16

    function brief(v) { return v >= 1000000 ? (v / 1000000).toFixed(1) + "M" : v >= 10000 ? Math.round(v / 1000) + "k" : v >= 1000 ? (v / 1000).toFixed(1) + "k" : "" + v }
    function pick(key) {
        if (feed) feed.filterNotices(key === chosen ? "all" : key)
        picked()
    }

    readonly property var sorts: [ { key: "all", label: "All" }, { key: "replies", label: "Replies" }, { key: "mentions", label: "Mentions" },
                                   { key: "reactions", label: "Reactions" }, { key: "zaps", label: "Zaps" } ]
    function number(key) {
        if (key === "all") return ""
        if (key === "zaps" && n.sats > 0) return " ⚡" + brief(n.sats)
        return n[key] > 0 ? " " + brief(n[key]) : ""
    }

    // Always one row. Short on room, the chips get tighter, then the text a
    // little smaller, then the numbers move to the tooltips.
    readonly property var fit: {
        // The ⚡ comes from another font and can be wider than it measures.
        const room = width - 24 - row.spacing * (sorts.length - 1) - (n.sats > 0 ? 8 : 0)
        const wide = (metrics, numbers) => sorts.reduce((sum, s) => sum + Math.ceil(metrics.advanceWidth(s.label + (numbers ? number(s.key) : ""))), 0)
        const pad = text => Math.min(8, Math.floor((room - text) / (sorts.length * 2)))
        for (const [metrics, size, numbers] of [[normal, 12, true], [small, 11, true], [normal, 12, false]]) {
            const p = pad(wide(metrics, numbers))
            if (p >= 4) return { size: size, numbers: numbers, pad: p }
        }
        return { size: 11, numbers: false, pad: Math.max(2, pad(wide(small, false))) }
    }
    FontMetrics { id: normal; font.family: Skin.bodyFont; font.pixelSize: 12 }
    FontMetrics { id: small; font.family: Skin.bodyFont; font.pixelSize: 11 }

    Row {
        id: row
        anchors { left: parent.left; top: parent.top; leftMargin: 12; topMargin: 4 }
        spacing: 4
        Repeater {
            model: bar.sorts
            Chip {
                id: chip
                required property var modelData
                readonly property string number: bar.number(modelData.key)
                checkable: false
                checked: bar.chosen === modelData.key
                leftPadding: bar.fit.pad; rightPadding: bar.fit.pad
                textSize: bar.fit.size
                text: modelData.label + (bar.fit.numbers ? number : "")
                Accessible.name: modelData.label + number
                ToolTip.visible: hovered && modelData.key !== "all"
                ToolTip.delay: 500
                ToolTip.text: (bar.fit.numbers || number.length === 0 ? "" : number.trim() + " · ") + "Last 24 hours"
                onClicked: bar.pick(modelData.key)
            }
        }
    }
}
