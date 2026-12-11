import QtQuick
import QtQuick.Layouts
import app.nevermore

// The slide-out column for profiles, threads and hashtags opened from links.
// Keeps a back stack; Escape or × closes it.
Item {
    id: detail
    property var stack: []
    readonly property string current: stack.length > 0 ? stack[stack.length - 1] : ""
    signal replyRequested(var note)
    signal linkActivated(string link)

    visible: stack.length > 0
    implicitWidth: visible ? 420 : 0

    function open(link) {
        // Specs from the app itself pass straight through; links get resolved.
        const spec = (link.startsWith("profile:") || link.startsWith("thread:") || link === "bookmarks") ? link : Nav.resolve(link)
        if (spec === "secret") {
            Actions.notify("That link is a secret key. Never share it, and treat that key as compromised.")
            return
        }
        if (spec.length === 0 || spec === current) return
        stack = stack.concat([spec])
    }
    function back() { stack = stack.slice(0, -1) }
    function close() { stack = [] }

    function titleFor(spec) {
        if (spec.startsWith("profile:")) return "Profile"
        if (spec.startsWith("thread:")) return "Thread"
        if (spec.startsWith("hashtag:")) return "#" + spec.slice(8)
        if (spec.startsWith("search:")) return "Search: " + spec.slice(7)
        if (spec === "bookmarks") return "Bookmarks"
        return ""
    }

    // Recreated for each spec so every view gets a fresh timeline.
    Loader {
        id: view
        anchors.fill: parent
        active: detail.current.length > 0
        sourceComponent: Component {
            DeckColumn {
                id: col
                readonly property string spec: detail.current
                title: detail.titleFor(spec)
                active: true
                model: Timeline { Component.onCompleted: open(col.spec) }
                banner: spec.startsWith("profile:") ? profileBanner : null
                titleActions: actionsRow
                onReplyRequested: (note) => detail.replyRequested(note)
                onLinkActivated: (link) => detail.linkActivated(link)

                Component {
                    id: profileBanner
                    ProfileHeader {
                        width: col.width
                        pubkey: col.spec.slice(8)
                        onOpenProfile: (hex) => detail.open("profile:" + hex)
                    }
                }
                Component {
                    id: actionsRow
                    Row {
                        spacing: 2
                        IconButton { visible: detail.stack.length > 1; iconPath: "M15 18l-6-6 6-6"; label: "Back"; onClicked: detail.back() }
                        IconButton { iconPath: Icons.close; label: "Close"; onClicked: detail.close() }
                    }
                }
            }
        }
    }
    // Reload when the spec changes (Loader keeps the item otherwise).
    onCurrentChanged: { view.active = false; view.active = current.length > 0 }

    Shortcut { sequence: "Escape"; enabled: detail.visible; onActivated: detail.back() }
}
