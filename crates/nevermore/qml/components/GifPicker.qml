import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Pick a GIF from gifverse.net: trending first, then search as you type.
// Picking adds it to the post's attachments (a link; nothing is uploaded).
Popup {
    id: picker
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.08)
    width: Math.min(620, parent.width - 48)
    height: Math.min(640, parent.height * 0.84)
    modal: true
    focus: true
    padding: 16
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.45) }

    readonly property var state: JSON.parse(Actions.gifsJson || "{}")
    readonly property var gifs: state.gifs || []

    onOpened: { query.text = ""; Actions.searchGifs(""); query.forceActiveFocus() }

    Timer { id: debounce; interval: 350; onTriggered: Actions.searchGifs(query.text) }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            TextField {
                id: query
                Layout.fillWidth: true
                placeholderText: "Search GIFs"
                color: Skin.text
                placeholderTextColor: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 15
                onTextEdited: debounce.restart()
                Keys.onEscapePressed: picker.close()
                background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.pill > 0 ? 19 : Skin.radius / 3
                    border.width: query.activeFocus ? 2 : 1; border.color: query.activeFocus ? Skin.link : Skin.line }
            }
            IconButton { iconPath: Icons.close; label: "Close"; onClicked: picker.close() }
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            visible: text.length > 0
            text: picker.state.loading ? "Loading…"
                : picker.state.error ? picker.state.error
                : picker.gifs.length === 0 && picker.state.query !== undefined ? "No GIFs found" : ""
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 13
        }
        GridView {
            id: grid
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            cellWidth: Math.floor(width / 3)
            cellHeight: Math.round(cellWidth * 0.72)
            model: picker.gifs
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            delegate: Item {
                id: cell
                required property var modelData
                width: grid.cellWidth
                height: grid.cellHeight
                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 3
                    radius: Skin.radius / 3
                    color: Skin.inset
                    clip: true
                    border.width: area.containsMouse ? 2 : 0
                    border.color: Skin.accent
                    AnimatedImage {
                        anchors.fill: parent
                        anchors.margins: area.containsMouse ? 2 : 0
                        source: cell.modelData.url
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        cache: true
                        // Only the hovered one moves: a grid of 30 playing GIFs is heavy.
                        playing: area.containsMouse && MediaPrefs.autoplayGifs
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: { Actions.addGif(cell.modelData.url); picker.close() }
                    }
                    ToolTip.visible: area.containsMouse && cell.modelData.title.length > 0
                    ToolTip.delay: 600
                    ToolTip.text: cell.modelData.title
                }
            }
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            text: "GIFs from gifverse.net. Searching sends your words there."
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: 11
        }
    }
}
