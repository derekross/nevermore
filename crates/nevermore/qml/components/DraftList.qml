import QtQuick
import QtQuick.Layouts
import app.nevermore

// Your note drafts, newest first: open one in the composer, or discard it.
ListView {
    id: list
    /// Leave this one out (the draft open in the composer).
    property string except: ""
    /// A draft was picked (the NoteDraft object).
    signal picked(var draft)
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    model: JSON.parse(NoteDrafts.listJson || "[]").filter(d => d.d !== list.except)

    function labelOf(d) {
        const who = (o, key) => o && o[key] ? o[key] : "someone"
        if (d.reply_to) return "Reply to " + who(d.reply_to, "author")
        if (d.quoting) return "Quoting " + who(d.quoting, "author")
        return "Note"
    }
    function savedOf(t) {
        const s = Math.max(0, Date.now() / 1000 - t)
        if (s < 60) return "just now"
        if (s < 3600) return Math.floor(s / 60) + "m ago"
        if (s < 86400) return Math.floor(s / 3600) + "h ago"
        return new Date(t * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
    }

    header: Text {
        width: list.width
        padding: 16
        visible: list.count === 0
        height: visible ? implicitHeight : 0
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        text: NoteDrafts.fetching ? "Looking for drafts on your relays…"
            : "No drafts. Close the composer with something written and it's kept here."
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 13
    }

    delegate: Rectangle {
        id: row
        required property var modelData
        width: list.width
        height: body.implicitHeight + 20
        color: hover.hovered ? Skin.surfaceRaised : "transparent"
        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: list.picked(row.modelData) }
        Accessible.role: Accessible.Button
        Accessible.name: list.labelOf(row.modelData) + ": " + (row.modelData.text || "")
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 8
            spacing: 8
            ColumnLayout {
                id: body
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    text: list.labelOf(row.modelData) + "  ·  " + list.savedOf(row.modelData.saved_at)
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
                Text {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    text: (row.modelData.typed || row.modelData.text || "").trim() || (row.modelData.quoting ? "(just the quote)" : "")
                    color: Skin.text
                    font.family: Skin.bodyFont
                    font.pixelSize: Skin.bodySize - 1
                }
            }
            IconButton {
                iconPath: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"
                label: "Discard draft"
                onClicked: NoteDrafts.remove(row.modelData.d)
            }
        }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Skin.line; opacity: 0.6 }
    }
}
