import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Edit your profile. Fields Nevermore doesn't show here are kept as they are.
Popup {
    id: editor
    property var profile: null
    property var fields: ({})

    function edit() { fields = JSON.parse(profile.fieldsJson || "{}"); open() }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(600, parent.width - 48)
    height: Math.min(720, parent.height - 48)
    modal: true
    focus: true
    padding: 20
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    readonly property var rows: [
        { key: "display_name", label: "Display name" },
        { key: "name", label: "Username" },
        { key: "about", label: "About", multi: true },
        { key: "picture", label: "Picture URL" },
        { key: "banner", label: "Banner URL" },
        { key: "website", label: "Website" },
        { key: "nip05", label: "Nostr address (NIP-05)" },
        { key: "lud16", label: "Lightning address (for zaps)" },
        { key: "shape", label: "Avatar shape (one emoji, e.g. 🔷; empty for a circle)" }
    ]

    contentItem: ColumnLayout {
        spacing: 10
        Text {
            textFormat: Text.PlainText
            text: "Edit profile"
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 4
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ColumnLayout {
                width: scroll.availableWidth
                spacing: 8
                Repeater {
                    model: editor.rows
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 4
                        Text { textFormat: Text.PlainText; text: modelData.label; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13 }
                        TextArea {
                            id: field
                            cursorDelegate: Caret { textArea: field }
                            Layout.fillWidth: true
                            Layout.preferredHeight: modelData.multi ? 100 : 38
                            wrapMode: modelData.multi ? TextEdit.Wrap : TextEdit.NoWrap
                            text: editor.fields[modelData.key] || ""
                            onTextChanged: editor.fields[modelData.key] = text
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: 14
                            background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                                border.width: field.activeFocus ? 2 : 1; border.color: field.activeFocus ? Skin.link : Skin.line }
                            Accessible.name: modelData.label
                            // Names, addresses and links aren't prose: only About is checked.
                            SpellCheck { id: fieldSpell; editor: field; checking: !!modelData.multi }
                            ContextMenu.menu: fieldSpell.menu
                            ContextMenu.onRequested: (p) => fieldSpell.prepare(p)
                        }
                    }
                }
            }
        }
        RowLayout {
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: "Your signer will ask you to approve."
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
            }
            Button {
                id: cancelEdit
                text: "Cancel"
                onClicked: editor.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelEdit.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancelEdit.visualFocus ? 2 : 1; border.color: cancelEdit.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: saveEdit
                text: "Save"
                enabled: !editor.profile.busy
                onClicked: { editor.profile.save(JSON.stringify(editor.fields)); editor.close() }
                contentItem: Text {
                    textFormat: Text.PlainText; text: saveEdit.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 14
                    font.weight: Font.DemiBold; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: Skin.accent
                    border.width: saveEdit.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
