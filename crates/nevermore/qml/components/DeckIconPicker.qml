import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Choose what stands for a deck: a line icon, an emoji, its initials, or
// whatever it gets on its own.
Popup {
    id: dialog
    property string deckId: ""
    property string deckName: ""
    property string current: ""
    property string tab: "icons"
    property var icons: []

    function ask(deck) {
        if (!deck) return
        deckId = deck.id; deckName = deck.name; current = deck.icon
        search.text = ""
        icons = JSON.parse(Decks.iconsJson(""))
        tab = current.startsWith("emoji:") ? "emoji" : "icons"
        open()
        show(tab)
    }
    function show(which) { tab = which; if (which === "emoji") emoji.start(); else search.forceActiveFocus() }
    function choose(icon) { Decks.setDeckIcon(deckId, icon); close() }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(392, parent.width - 48)
    // Tall enough for every line icon at once.
    height: Math.min(566, parent.height - 48)
    modal: true
    focus: true
    padding: 18
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    component Choice: AbstractButton {
        id: choice
        property bool on: false
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        Accessible.checkable: true
        Accessible.checked: on
        Accessible.name: text
        implicitHeight: 32
        implicitWidth: choiceText.implicitWidth + 24
        background: Rectangle {
            radius: Skin.pill > 0 ? height / 2 : 2
            color: choice.on ? Skin.surfaceRaised : choice.hovered ? Qt.alpha(Skin.surfaceRaised, 0.6) : "transparent"
            border.width: choice.visualFocus ? 2 : 1
            border.color: choice.visualFocus ? Skin.link : choice.on ? Skin.lineActive : Skin.line
        }
        contentItem: Text {
            id: choiceText
            textFormat: Text.PlainText
            text: choice.text
            color: choice.on || choice.hovered ? Skin.text : Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            Layout.fillWidth: true
            textFormat: Text.PlainText
            text: "Icon for " + dialog.deckName
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Choice { text: "Icons"; on: dialog.tab === "icons"; onClicked: dialog.show("icons") }
            Choice { text: "Emoji"; on: dialog.tab === "emoji"; onClicked: dialog.show("emoji") }
            Item { Layout.fillWidth: true }
        }
        ColumnLayout {
            visible: dialog.tab === "icons"
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8
            Field {
                id: search
                Layout.fillWidth: true
                placeholderText: "Search icons"
                onTextChanged: if (dialog.visible) dialog.icons = JSON.parse(Decks.iconsJson(text))
                onAccepted: if (text.length > 0 && dialog.icons.length > 0) dialog.choose(dialog.icons[0].icon)
            }
            GridView {
                id: iconGrid
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                cellWidth: Math.floor(width / 8)
                cellHeight: 44
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                model: dialog.icons
                delegate: AbstractButton {
                    id: cell
                    required property var modelData
                    readonly property bool on: modelData.icon === dialog.current
                    width: iconGrid.cellWidth - 2
                    height: 42
                    hoverEnabled: true
                    focusPolicy: Qt.TabFocus
                    Accessible.name: modelData.label + (on ? ", chosen" : "")
                    ToolTip.visible: hovered
                    ToolTip.text: modelData.label
                    ToolTip.delay: 400
                    onClicked: dialog.choose(modelData.icon)
                    background: Rectangle {
                        radius: Math.min(8, Skin.radius / 2)
                        color: cell.on ? Skin.surfaceRaised : cell.hovered ? Skin.inset : "transparent"
                        border.width: cell.visualFocus ? 2 : cell.on ? 1 : 0
                        border.color: cell.visualFocus ? Skin.link : Skin.lineActive
                    }
                    contentItem: Item {
                        Icon { anchors.centerIn: parent; size: 22; path: cell.modelData.path; color: cell.on || cell.hovered ? Skin.text : Skin.textMuted }
                    }
                }
                Text {
                    visible: dialog.icons.length === 0
                    textFormat: Text.PlainText
                    text: "No icons match “" + search.text + "”"
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 13
                }
            }
        }
        EmojiGrid {
            id: emoji
            visible: dialog.tab === "emoji"
            Layout.fillWidth: true
            Layout.fillHeight: true
            standardOnly: true
            onPicked: (text) => dialog.choose("emoji:" + text)
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Choice { text: "Automatic"; on: dialog.current === ""; onClicked: dialog.choose("") }
            Choice { text: "Initials"; on: dialog.current === "initials"; onClicked: dialog.choose("initials") }
            Item { Layout.fillWidth: true }
            Choice { text: "Cancel"; onClicked: dialog.close() }
        }
    }
}
