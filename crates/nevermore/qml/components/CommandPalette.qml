import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Ctrl+K: every command by name. Pasted links open; anything else can be
// searched for or handed to the assistant.
Popup {
    id: cmd
    /// [{label, key, run}] from the window.
    property var commands: []
    /// Called with free text that isn't a command: (text) => ...
    property var askWith: null
    property var searchWith: null
    property var openLinkWith: null
    property int selected: 0

    readonly property string query: input.text.trim()
    readonly property bool isLink: /^(nostr:)?(npub|nprofile|note|nevent|naddr)1[0-9a-z]+$/.test(query)
    readonly property var matches: {
        const q = query.toLowerCase()
        let found = commands
        if (q.length > 0) {
            // Every word must appear; label starts rank first.
            const words = q.split(/\s+/)
            found = commands.filter(c => words.every(w => c.label.toLowerCase().indexOf(w) >= 0))
            found.sort((a, b) => (b.label.toLowerCase().startsWith(q) ? 1 : 0) - (a.label.toLowerCase().startsWith(q) ? 1 : 0))
        }
        found = found.slice(0, 9)
        if (isLink) found = [{ label: "Open " + query.slice(0, 24) + "…", key: "", run: () => cmd.openLinkWith && cmd.openLinkWith(query) }].concat(found)
        else if (q.length > 0) {
            found = found.concat([
                { label: "Search for “" + query + "”", key: "/", run: () => cmd.searchWith && cmd.searchWith(query) },
                { label: (Decks.assistant.length > 0 ? "✦ Build a column: “" : "Search for “") + query + "”", key: "", run: () => cmd.askWith && cmd.askWith(query) }
            ])
        }
        return found
    }
    function runSelected() {
        const c = matches[selected]
        if (!c) return
        close()
        c.run()
    }

    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.16)
    width: Math.min(640, parent.width - 48)
    modal: true
    focus: true
    padding: 0
    onOpened: { selected = 0; input.forceActiveFocus() }
    onClosed: input.text = ""

    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 0
        TextField {
            id: input
            Layout.fillWidth: true
            Layout.preferredHeight: 56
            leftPadding: 20
            placeholderText: "Type a command, paste a link, or ask for a feed"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 16
            background: Item {}
            Accessible.name: "Command or request"
            onTextChanged: cmd.selected = 0
            Keys.onEscapePressed: cmd.close()
            Keys.onDownPressed: cmd.selected = Math.min(cmd.selected + 1, cmd.matches.length - 1)
            Keys.onUpPressed: cmd.selected = Math.max(cmd.selected - 1, 0)
            Keys.onReturnPressed: cmd.runSelected()
            Keys.onEnterPressed: cmd.runSelected()
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        Repeater {
            model: cmd.matches
            ItemDelegate {
                required property var modelData
                required property int index
                Layout.fillWidth: true
                Layout.preferredHeight: 42
                leftPadding: 20
                rightPadding: 20
                highlighted: index === cmd.selected
                onClicked: { cmd.selected = index; cmd.runSelected() }
                Accessible.name: modelData.label
                contentItem: RowLayout {
                    Text {
                        Layout.fillWidth: true
                        text: modelData.label
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: index === cmd.selected ? Skin.text : Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: 14
                    }
                    Text {
                        textFormat: Text.PlainText
                        visible: modelData.key.length > 0
                        text: modelData.key
                        color: Skin.textMuted
                        font.family: Skin.monoFont
                        font.pixelSize: 11
                    }
                }
                background: Rectangle {
                    color: index === cmd.selected || parent.hovered ? Skin.surfaceRaised : "transparent"
                    Rectangle { visible: index === cmd.selected; width: 3; height: parent.height; color: Skin.accent }
                }
            }
        }
        Text {
            textFormat: Text.PlainText
            visible: cmd.matches.length === 0
            Layout.fillWidth: true
            padding: 20
            text: "Nothing matches."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 14
        }
        Item { Layout.preferredHeight: 8 }
    }
}
