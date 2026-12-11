import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Search: people as you type (your network first); Enter searches notes and
// articles in a column (this computer first, then search relays).
Popup {
    id: box
    signal openSpec(string spec)
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.14)
    width: Math.min(620, parent.width - 48)
    modal: true
    focus: true
    padding: 0
    onOpened: { input.text = ""; input.forceActiveFocus() }
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    Timer { id: debounce; interval: 250; onTriggered: Actions.searchPeople(input.text) }
    readonly property var people: Actions.peopleJson.length > 0 ? JSON.parse(Actions.peopleJson) : []

    function search() {
        const q = input.text.trim()
        if (q.length === 0) return
        // Pasted links and keys open directly.
        if (/^(nostr:)?(npub|nprofile|note|nevent|naddr|nsec)1/.test(q)) box.openSpec(q.startsWith("nostr:") ? q : "nostr:" + q)
        else if (q.startsWith("#") && q.indexOf(" ") < 0) box.openSpec("hashtag:" + q.slice(1))
        else box.openSpec("search:" + q)
        box.close()
    }

    contentItem: ColumnLayout {
        spacing: 0
        TextField {
            id: input
            Layout.fillWidth: true
            Layout.preferredHeight: 56
            leftPadding: 20
            placeholderText: "Search people, notes, #hashtags, or paste a nostr link"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 16
            background: Item {}
            Accessible.name: "Search"
            onTextChanged: debounce.restart()
            onAccepted: box.search()
            Keys.onEscapePressed: box.close()
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        ItemDelegate {
            Layout.fillWidth: true
            visible: input.text.trim().length > 0
            leftPadding: 20
            implicitHeight: 44
            text: "Search notes and articles for “" + input.text.trim() + "”"
            onClicked: box.search()
            contentItem: Text {
                textFormat: Text.PlainText; text: parent.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 14
                verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight }
            background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
        }
        Repeater {
            model: input.text.trim().length >= 2 ? box.people : []
            ItemDelegate {
                required property var modelData
                Layout.fillWidth: true
                leftPadding: 20
                implicitHeight: 48
                onClicked: { box.openSpec("profile:" + modelData.pubkey); box.close() }
                contentItem: RowLayout {
                    spacing: 10
                    Text { text: modelData.name; textFormat: Text.PlainText; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14 }
                    Text { Layout.fillWidth: true; text: modelData.nip05; textFormat: Text.PlainText; elide: Text.ElideRight
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                }
                background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent" }
            }
        }
        Item { Layout.preferredHeight: 6 }
    }
}
