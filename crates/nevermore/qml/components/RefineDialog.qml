import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// ✦ Refine: change one column in plain words ("less memes", "more from
// Mara"). The assistant rewrites the column's form; you see exactly what
// would change and apply it, and the column menu can undo it.
Popup {
    id: dialog
    property string columnId: ""
    property string columnTitle: ""
    property var before: null
    property var after: null
    property string explanation: ""
    property string error: ""
    property bool waiting: false
    readonly property var lines: after ? JSON.parse(Decks.formDiff(JSON.stringify(before), JSON.stringify(after))) : []
    // Called with (columnId, previous form JSON) when a change is applied.
    signal applied(string columnId, string previousJson)

    function refine(id, title) {
        columnId = id; columnTitle = title; after = null; explanation = ""; error = ""; waiting = false
        before = JSON.parse(Decks.formFor(id)); ask.text = ""; open(); ask.forceActiveFocus()
    }
    function apply() {
        if (!after || lines.length === 0) return
        applied(columnId, JSON.stringify(before))
        Decks.saveForm(columnId, JSON.stringify(after))
        close()
    }
    function send() {
        if (ask.text.trim().length === 0 || waiting) return
        error = ""; waiting = true
        Decks.compile(ask.text, JSON.stringify(after || before))
    }

    Connections {
        target: Decks
        enabled: dialog.opened && dialog.waiting
        function onCompiled(formJson, why) { dialog.waiting = false; dialog.after = JSON.parse(formJson); dialog.explanation = why }
        function onFormError(message) { dialog.waiting = false; dialog.error = message }
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(560, parent.width - 48)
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
        property bool primary: false
        contentItem: Text {
            textFormat: Text.PlainText; text: b.text; font.family: Skin.bodyFont; font.pixelSize: 13
            color: b.primary ? Skin.onAccent : Skin.text
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 34; implicitWidth: 90; radius: Skin.pill > 0 ? 17 : Skin.radius / 3
            color: b.primary ? (b.enabled ? Skin.accent : Skin.line) : "transparent"
            border.width: b.visualFocus ? 2 : (b.primary ? 0 : 1); border.color: b.visualFocus ? Skin.link : Skin.line
        }
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text {
            Layout.fillWidth: true
            text: "✦ Refine “" + dialog.columnTitle + "”"
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 6
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            Layout.fillWidth: true
            text: "Say what to change, for example “less memes”, “more from Mara” or “only things with code”. You'll see the change before it's made."
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Field {
                id: ask
                Layout.fillWidth: true
                placeholderText: "What should change?"
                enabled: !dialog.waiting
                onAccepted: dialog.send()
            }
            Action { text: dialog.waiting ? "Thinking…" : "Refine"; enabled: !dialog.waiting && ask.text.trim().length > 0; onClicked: dialog.send() }
        }
        Text {
            Layout.fillWidth: true
            visible: dialog.error.length > 0
            text: dialog.error
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }
        Text {
            Layout.fillWidth: true
            visible: dialog.explanation.length > 0
            text: dialog.explanation
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            Layout.fillWidth: true
            visible: dialog.after !== null && dialog.lines.length === 0
            text: "That wouldn't change anything in this column. Try saying it another way."
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }
        ListView {
            id: changes
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 260)
            visible: dialog.lines.length > 0
            clip: true
            model: dialog.lines
            spacing: 4
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { visible: changes.contentHeight > changes.height + 1 }
            delegate: Text {
                required property string modelData
                width: ListView.view.width - 12
                text: modelData.startsWith("+ ") || modelData.startsWith("− ") ? modelData : "•  " + modelData
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: modelData.startsWith("− ") ? Skin.dangerText : modelData.startsWith("+ ") ? Skin.link : Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 1
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 4
            Item { Layout.fillWidth: true }
            Action { text: "Cancel"; onClicked: dialog.close() }
            Action {
                text: "Apply"
                primary: true
                enabled: dialog.lines.length > 0 && !dialog.waiting
                onClicked: dialog.apply()
            }
        }
    }
}
