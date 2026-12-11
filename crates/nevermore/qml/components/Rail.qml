import QtQuick
import QtQuick.Layouts
import app.nevermore

// Left navigation rail for the Gothic (flat) and Neon (floating pill) skins.
Rectangle {
    id: rail
    property string current: "decks"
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
        Repeater {
            model: [
                { key: "decks", icon: Icons.decks, label: "Decks" },
                { key: "search", icon: Icons.search, label: "Search" },
                { key: "messages", icon: Icons.messages, label: "Messages" },
                { key: "notifications", icon: Icons.bell, label: "Notifications" },
                { key: "bookmarks", icon: Icons.bookmark, label: "Bookmarks" },
                { key: "assistant", icon: Icons.sparkle, label: "Assistant" }
            ]
            IconButton {
                required property var modelData
                Layout.alignment: Qt.AlignHCenter
                iconPath: modelData.icon
                label: modelData.label
                selected: rail.current === modelData.key
                onClicked: rail.navigate(modelData.key)
            }
        }
        Item { Layout.fillHeight: true }
        IconButton { Layout.alignment: Qt.AlignHCenter; iconPath: Icons.person; label: "My profile"
            onClicked: rail.navigate("profile") }
        IconButton { Layout.alignment: Qt.AlignHCenter; iconPath: Icons.settings; label: "Settings"
            onClicked: rail.navigate("settings") }
    }
}
