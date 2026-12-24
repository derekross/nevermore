import QtQuick
import QtQuick.Controls.Basic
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
    /// Your decks, and which one shows. Folded under Decks until it's clicked.
    property var decks: []
    property int currentDeck: 0
    property bool decksOpen: false
    signal navigate(string target)
    signal deckSelected(int index)
    signal deckMenuRequested()
    /// A deck's button: the first letters of its first two words (an emoji
    /// is two characters here, and half of one draws as a broken box).
    function initials(name) {
        return name.trim().split(/\s+/).slice(0, 2).map(w => (w.match(/^[\uD800-\uDBFF][\uDC00-\uDFFF]/) || [w.charAt(0)])[0]).join("").toUpperCase() || "?"
    }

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
        IconButton {
            id: decksButton
            readonly property var deck: rail.decks[rail.currentDeck]
            Layout.alignment: Qt.AlignHCenter
            iconPath: Icons.decks
            label: (rail.decksOpen ? "Hide your decks" : "Decks") + (deck ? " · " + deck.name : "")
            selected: rail.current === "decks"
            Accessible.checkable: true
            Accessible.checked: rail.decksOpen
            onClicked: rail.decksOpen = !rail.decksOpen
            TapHandler { acceptedButtons: Qt.RightButton; onTapped: rail.deckMenuRequested() }
            // Points down while the decks are showing.
            Text {
                anchors { right: parent.right; verticalCenter: parent.verticalCenter; rightMargin: -5 }
                textFormat: Text.PlainText
                text: "›"
                rotation: rail.decksOpen ? 90 : 0
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 14
            }
        }
        ListView {
            id: deckButtons
            visible: rail.decksOpen
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 44
            // Scrolls when the window is too short for all of them.
            Layout.preferredHeight: Math.min(contentHeight, Math.max(76, rail.height - 660))
            clip: true
            spacing: 4
            boundsBehavior: Flickable.StopAtBounds
            model: rail.decksOpen ? rail.decks : []
            onVisibleChanged: if (visible) positionViewAtIndex(rail.currentDeck, ListView.Contain)
            delegate: AbstractButton {
                id: deckButton
                required property int index
                required property var modelData
                readonly property bool current: index === rail.currentDeck
                width: 44
                height: 36
                hoverEnabled: true
                focusPolicy: Qt.TabFocus
                Accessible.name: "Deck " + modelData.name + (current ? ", showing" : "")
                ToolTip.visible: hovered
                ToolTip.text: modelData.name + " (" + modelData.columns.length + ")"
                ToolTip.delay: 300
                onClicked: rail.deckSelected(index)
                background: Rectangle {
                    radius: Skin.avatarRound ? height / 2 : Skin.radius / 2
                    color: deckButton.current ? Skin.surfaceRaised : deckButton.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
                    border.width: deckButton.visualFocus ? 2 : deckButton.current ? 1 : 0
                    border.color: deckButton.visualFocus ? Skin.link : Skin.lineActive
                }
                contentItem: Text {
                    textFormat: Text.PlainText
                    text: rail.initials(deckButton.modelData.name)
                    color: deckButton.current || deckButton.hovered ? Skin.text : Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 13
                    font.weight: deckButton.current ? Font.DemiBold : Font.Normal
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }
        AbstractButton {
            id: deckMore
            visible: rail.decksOpen
            Layout.alignment: Qt.AlignHCenter
            implicitWidth: 44
            implicitHeight: 28
            hoverEnabled: true
            focusPolicy: Qt.TabFocus
            Accessible.name: "Add or change decks"
            ToolTip.visible: hovered
            ToolTip.text: "Add or change decks"
            ToolTip.delay: 600
            onClicked: rail.deckMenuRequested()
            background: Rectangle {
                radius: Skin.avatarRound ? height / 2 : Skin.radius / 2
                color: deckMore.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
                border.width: deckMore.visualFocus ? 2 : 0
                border.color: Skin.link
            }
            contentItem: Text {
                textFormat: Text.PlainText
                text: "⋯"
                color: deckMore.hovered ? Skin.text : Skin.textMuted
                font.pixelSize: 16
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }
        }
        Repeater {
            model: [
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
