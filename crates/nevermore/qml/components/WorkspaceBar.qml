import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Waybar-style top bar for the Omarchy skin: decks as numbered workspaces.
Rectangle {
    id: bar
    property var decks: []
    property int currentDeck: 0
    property string status: ""
    signal deckSelected(int index)
    signal paletteRequested()
    signal sendOpened()
    property bool sending: false
    property bool sendFailed: false
    property string sendProgress: ""
    property real sendFraction: -1

    implicitHeight: 40
    color: Skin.bg

    Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Skin.line }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        spacing: 16

        Text { textFormat: Text.PlainText; text: "nevermore"; color: Skin.accent; font.family: Skin.monoFont; font.pixelSize: 12; font.weight: Font.DemiBold }

        Row {
            spacing: 4
            Repeater {
                model: bar.decks
                AbstractButton {
                    id: tab
                    required property int index
                    required property var modelData
                    implicitHeight: 28
                    implicitWidth: tabRow.implicitWidth + 20
                    focusPolicy: Qt.TabFocus
                    Accessible.name: "Deck " + (index + 1) + ", " + modelData.name
                    onClicked: bar.deckSelected(index)
                    background: Rectangle {
                        color: tab.index === bar.currentDeck ? Skin.accent : Skin.surfaceRaised
                        border.width: tab.visualFocus ? 2 : 0
                        border.color: Skin.link
                    }
                    contentItem: Item {
                        component Label: Text {
                            textFormat: Text.PlainText
                            color: tab.index === bar.currentDeck ? Skin.onAccent : Skin.textMuted
                            font.family: Skin.monoFont
                            font.pixelSize: 12
                            font.weight: tab.index === bar.currentDeck ? Font.DemiBold : Font.Normal
                        }
                        Row {
                            id: tabRow
                            anchors.centerIn: parent
                            spacing: 6
                            Label { textFormat: Text.PlainText; text: tab.index + 1; anchors.verticalCenter: parent.verticalCenter }
                            DeckFace { anchors.verticalCenter: parent.verticalCenter; deck: tab.modelData; initials: false; size: 14
                                color: tab.index === bar.currentDeck ? Skin.onAccent : Skin.textMuted }
                            Label { textFormat: Text.PlainText; text: tab.modelData.name.toLowerCase(); anchors.verticalCenter: parent.verticalCenter }
                        }
                    }
                }
            }
        }

        Item { Layout.fillWidth: true }

        Text { textFormat: Text.PlainText; text: bar.status; color: Skin.textMuted; font.family: Skin.monoFont; font.pixelSize: 12 }
        SendIndicator { bar: true; sending: bar.sending; failed: bar.sendFailed; progress: bar.sendProgress; fraction: bar.sendFraction; onClicked: bar.sendOpened() }

        AbstractButton {
            id: paletteBtn
            implicitHeight: 28
            implicitWidth: pLabel.implicitWidth + 20
            Accessible.name: "Open command palette"
            onClicked: bar.paletteRequested()
            background: Rectangle { color: "transparent"; border.width: paletteBtn.visualFocus ? 2 : 1; border.color: paletteBtn.visualFocus ? Skin.link : Skin.line }
            contentItem: Text {
                textFormat: Text.PlainText; id: pLabel; text: "ctrl+k"; color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
    }
}
