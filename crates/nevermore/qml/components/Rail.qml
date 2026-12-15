import QtQuick
import QtQuick.Layouts
import app.nevermore

// Left navigation rail for the Gothic (flat) and Neon (floating pill) skins.
Rectangle {
    id: rail
    property string current: "decks"
    /// Lenore's column is showing (its button stays lit).
    property bool lenoreShown: false
    /// Conversations with unread messages.
    property int unread: 0
    /// Notifications since you last looked.
    property int unreadNotifications: 0
    /// A post sending in the background, or one that failed.
    property bool sending: false
    property bool sendFailed: false
    property string sendProgress: ""
    property real sendFraction: -1
    signal navigate(string target)

    implicitWidth: Skin.chrome === "floatingRail" ? 60 : 64
    color: Skin.rail
    radius: Skin.chrome === "floatingRail" ? 30 : 0
    border.width: Skin.chrome === "floatingRail" ? 1 : 0
    border.color: Skin.line

    Rectangle {
        visible: Skin.chrome === "rail"
        anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
        width: 1
        color: Skin.line
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 18
        anchors.bottomMargin: 18
        spacing: 6

        RavenMark { Layout.alignment: Qt.AlignHCenter; size: 34 }
        Item { Layout.preferredHeight: 14 }

        IconButton { Layout.alignment: Qt.AlignHCenter; iconPath: Icons.compose; label: "Write a note"; primary: Skin.glow
            onClicked: rail.navigate("compose") }
        SendIndicator { Layout.alignment: Qt.AlignHCenter; sending: rail.sending; failed: rail.sendFailed; progress: rail.sendProgress; fraction: rail.sendFraction
            onClicked: rail.navigate("compose") }
        Repeater {
            model: [
                { key: "decks", icon: Icons.decks, label: "Decks" },
                { key: "search", icon: Icons.search, label: "Search" },
                { key: "messages", icon: Icons.messages, label: "Messages" },
                { key: "notifications", icon: Icons.bell, label: "Notifications" },
                { key: "bookmarks", icon: Icons.bookmark, label: "Bookmarks" },
                { key: "drafts", icon: Icons.drafts, label: "Drafts" },
                { key: "assistant", icon: Icons.sparkle, label: "Lenore" }
            ]
            IconButton {
                required property var modelData
                Layout.alignment: Qt.AlignHCenter
                id: railButton
                iconPath: modelData.icon
                readonly property int count: modelData.key === "messages" ? rail.unread : modelData.key === "notifications" ? rail.unreadNotifications : 0
                label: modelData.label + (count > 0 ? " (" + (count >= 100 ? "99+" : count) + (modelData.key === "messages" ? " unread)" : " new)") : "")
                selected: rail.current === modelData.key || (modelData.key === "assistant" && rail.lenoreShown)
                onClicked: rail.navigate(modelData.key)
                Rectangle {
                    visible: railButton.count > 0
                    anchors { right: parent.right; top: parent.top; rightMargin: 2; topMargin: 2 }
                    width: Math.max(16, badgeText.implicitWidth + 8)
                    height: 16
                    radius: 8
                    color: Skin.accent
                    Text {
                        textFormat: Text.PlainText
                        id: badgeText
                        anchors.centerIn: parent
                        text: railButton.count > 9 ? "9+" : railButton.count
                        color: Skin.onAccent
                        font.family: Skin.bodyFont
                        font.pixelSize: 10
                        font.weight: Font.DemiBold
                    }
                }
            }
        }
        Item { Layout.fillHeight: true }
        IconButton { Layout.alignment: Qt.AlignHCenter; iconPath: Icons.person; label: "My profile"
            onClicked: rail.navigate("profile") }
        IconButton { Layout.alignment: Qt.AlignHCenter; iconPath: Icons.settings; label: "Settings"
            onClicked: rail.navigate("settings") }
    }
}
