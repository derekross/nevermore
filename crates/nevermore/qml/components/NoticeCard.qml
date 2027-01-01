import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// What people did with one note in a day: faces, "Edgar and 9 others liked
// your note", the emoji used, the sats, and the note. Opened up, everyone.
ColumnLayout {
    id: card
    /// The card (JSON, see `Timeline.group_json`).
    property string group: ""
    property string rowKey: ""
    property var feed: null
    property string age: ""
    property string context: ""
    property bool open: false
    signal linkActivated(string link)
    signal toggled()

    readonly property var g: group.length > 0 ? JSON.parse(group) : ({ who: "", did: "", sats: 0, faces: [], count: 0, everyone: 0, people: [] })
    // Read again whenever the card changes while it's open.
    readonly property var everyone: open && feed && group.length > 0 ? (JSON.parse(feed.groupPeople(rowKey) || "{}").people || []) : []
    spacing: 8

    function mayLoad(p) { return p.load || MediaPrefs.strangerMedia }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        // Overlapping faces, newest first.
        Item {
            id: faces
            readonly property int shown: Math.min(card.g.people.length, Math.max(1, Math.floor((card.width - 90) / 24)))
            implicitWidth: shown > 0 ? 32 + (shown - 1) * 24 : 0
            implicitHeight: 32
            Repeater {
                model: card.g.people.slice(0, faces.shown)
                Item {
                    id: face
                    required property var modelData
                    required property int index
                    x: index * 24
                    z: 10 - index
                    width: 32; height: 32
                    // Solid, so the face behind doesn't show through.
                    Rectangle { anchors.fill: parent; anchors.margins: -1; radius: Skin.avatarRound ? width / 2 : Math.max(2, Skin.radius / 6); color: Skin.bg }
                    Avatar {
                        size: 32
                        url: face.modelData.avatar; shape: face.modelData.shape; name: face.modelData.name
                        allowed: card.mayLoad(face.modelData)
                    }
                    HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
                    ToolTip.visible: over.hovered
                    ToolTip.text: modelData.name
                    ToolTip.delay: 400
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.linkActivated("profile:" + face.modelData.pubkey) }
                }
            }
        }
        Item { Layout.fillWidth: true }
        Text {
            textFormat: Text.PlainText
            text: card.age
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 2
        }
        IconButton {
            visible: card.g.count > 1 || (card.g.count === 1 && card.g.sats > 0)
            iconPath: card.open ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6"
            label: card.open ? "Show less" : "Show everyone"
            onClicked: card.toggled()
        }
    }
    Text {
        Layout.fillWidth: true
        textFormat: Text.StyledText
        text: "<b>" + plain(card.g.who) + "</b> " + plain(card.g.did)
        function plain(s) { return s.split("&").join("&amp;").split("<").join("&lt;").split(">").join("&gt;") }
        wrapMode: Text.Wrap
        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize
    }
    // The emoji used and how often, and the sats.
    Flow {
        Layout.fillWidth: true
        spacing: 6
        visible: card.g.sats > 0 || card.g.faces.length > 1 || (card.g.faces.length === 1 && card.g.faces[0][0] !== "❤️")
        Repeater {
            model: card.g.faces.slice(0, 12)
            Rectangle {
                id: tally
                required property var modelData
                readonly property bool picture: !!modelData[1] && MediaPrefs.strangerMedia
                width: tallyRow.implicitWidth + 16; height: 24
                radius: Skin.pill > 0 ? 12 : 0
                color: "transparent"; border.width: 1; border.color: Skin.line
                Row {
                    id: tallyRow
                    anchors.centerIn: parent
                    spacing: 4
                    Image {
                        visible: tally.picture; source: tally.picture ? tally.modelData[1] : ""
                        anchors.verticalCenter: parent.verticalCenter
                        width: 16; height: 16; sourceSize.width: 32; sourceSize.height: 32
                        fillMode: Image.PreserveAspectFit; asynchronous: true
                    }
                    Text { textFormat: Text.PlainText; visible: !tally.picture; text: tally.modelData[0]; anchors.verticalCenter: parent.verticalCenter; height: 16; verticalAlignment: Text.AlignVCenter; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13 }
                    Text { textFormat: Text.PlainText; visible: tally.modelData[2] > 1; text: tally.modelData[2]; anchors.verticalCenter: parent.verticalCenter; height: 16; verticalAlignment: Text.AlignVCenter; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
                }
            }
        }
        Rectangle {
            visible: card.g.sats > 0
            width: satsText.implicitWidth + 16; height: 24
            radius: Skin.pill > 0 ? 12 : 0
            color: "transparent"; border.width: 1; border.color: Skin.accent
            Text {
                id: satsText
                anchors.centerIn: parent
                textFormat: Text.PlainText
                text: "⚡ " + Number(card.g.sats).toLocaleString(Qt.locale(), "f", 0) + " sats"
                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            }
        }
    }
    ContextNote {
        visible: card.context.length > 0
        Layout.fillWidth: true
        note: card.context.length > 0 ? JSON.parse(card.context) : ({})
        onOpen: (spec) => card.linkActivated(spec)
    }
    // Opened up: who did what.
    Column {
        Layout.fillWidth: true
        visible: card.open
        spacing: 4
        Repeater {
            model: card.everyone
            RowLayout {
                id: one
                required property var modelData
                width: parent ? parent.width : 0
                spacing: 8
                Avatar {
                    Layout.alignment: Qt.AlignTop
                    size: 24
                    url: one.modelData.avatar; shape: one.modelData.shape; name: one.modelData.name
                    allowed: card.mayLoad(one.modelData)
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    Text {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: one.modelData.name
                        elide: Text.ElideRight
                        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.linkActivated("profile:" + one.modelData.pubkey) }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        textFormat: Text.PlainText
                        text: one.modelData.words
                        wrapMode: Text.Wrap
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1
                    }
                }
                Text {
                    Layout.alignment: Qt.AlignTop
                    textFormat: Text.PlainText
                    text: one.modelData.zapped ? "⚡ " + Number(one.modelData.sats).toLocaleString(Qt.locale(), "f", 0) : one.modelData.reposted ? "↻" : one.modelData.face
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 1
                }
            }
        }
        Text {
            visible: card.open && card.g.count > card.everyone.length
            textFormat: Text.PlainText
            text: "and " + (card.g.count - card.everyone.length) + " more"
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize - 2
        }
    }
}
