import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Show JSON: an event exactly as it was signed, to read or copy.
Popup {
    id: dialog
    property string eventId: ""
    property string json: ""
    property bool loading: false

    function show(id) {
        eventId = id; json = ""; loading = true
        open()
        Actions.loadEventJson(id)
    }

    Connections {
        target: Actions
        enabled: dialog.opened
        function onEventJsonReady(id, text) { if (id === dialog.eventId) { dialog.loading = false; dialog.json = text } }
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(760, parent.width - 48)
    height: Math.min(640, parent.height - 48)
    modal: true
    focus: true
    padding: 20
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    component Action: Button {
        id: b
        contentItem: Text {
            textFormat: Text.PlainText; text: b.text; font.family: Skin.bodyFont; font.pixelSize: 13; color: Skin.text
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 34; implicitWidth: 90; radius: Skin.pill > 0 ? 17 : Skin.radius / 3
            color: "transparent"; border.width: b.visualFocus ? 2 : 1; border.color: b.visualFocus ? Skin.link : Skin.line
        }
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            Layout.fillWidth: true
            text: "Event JSON"
            textFormat: Text.PlainText
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            TextArea {
                id: area
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.WrapAnywhere
                textFormat: TextEdit.PlainText
                text: dialog.loading ? "Loading…" : (dialog.json.length > 0 ? dialog.json : "This event isn't stored here and no relay had it.")
                color: Skin.text
                selectionColor: Skin.accent
                selectedTextColor: Skin.onAccent
                font.family: Skin.monoFont
                font.pixelSize: 12
                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3; border.width: 1; border.color: Skin.line }
                Accessible.name: "Event JSON"
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            Action { text: "Copy"; enabled: dialog.json.length > 0; onClicked: { area.selectAll(); area.copy(); area.deselect(); Actions.notify("Copied") } }
            Action { text: "Close"; onClicked: dialog.close() }
        }
    }
}
