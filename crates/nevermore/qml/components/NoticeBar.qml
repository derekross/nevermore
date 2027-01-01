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
    implicitHeight: flow.implicitHeight + 16

    function brief(v) { return v >= 1000000 ? (v / 1000000).toFixed(1) + "M" : v >= 10000 ? Math.round(v / 1000) + "k" : v >= 1000 ? (v / 1000).toFixed(1) + "k" : "" + v }
    function pick(key) {
        if (feed) feed.filterNotices(key === chosen ? "all" : key)
        picked()
    }

    Flow {
        id: flow
        anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 12; rightMargin: 12; topMargin: 4 }
        spacing: 4
        Repeater {
            model: [ { key: "all", label: "All" }, { key: "replies", label: "Replies" }, { key: "mentions", label: "Mentions" },
                     { key: "reactions", label: "Reactions" }, { key: "zaps", label: "Zaps" }, { key: "tagged", label: "Tagged" } ]
            Chip {
                id: chip
                required property var modelData
                readonly property int count: bar.n[modelData.key] || 0
                checkable: false
                checked: bar.chosen === modelData.key
                leftPadding: 8; rightPadding: 8
                text: modelData.label + (modelData.key === "zaps" && bar.n.sats > 0 ? " ⚡" + bar.brief(bar.n.sats) : count > 0 ? " " + bar.brief(count) : "")
                ToolTip.visible: hovered && modelData.key !== "all"
                ToolTip.delay: 500
                ToolTip.text: modelData.key === "tagged" ? "Posts that only tag you" : "Last 24 hours"
                onClicked: bar.pick(modelData.key)
            }
        }
    }
}
