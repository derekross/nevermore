import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Writing an article (NIP-23): markdown on the left, the reader's view on
// the right. Saves to this computer as you type; "Save draft to relays"
// stores an encrypted copy (NIP-37) to continue elsewhere.
Popup {
    id: editor
    signal openArticle(string spec)

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(1280, parent.width - 48)
    height: parent.height - 48
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.6) }

    property string d: ""
    property var publishedAt: null
    property bool dirty: false
    property bool showDrafts: false
    property bool confirmPublish: false

    function draft() {
        return JSON.stringify({ d: editor.d, title: titleField.text, summary: summaryField.text, image: imageField.text,
            hashtags: tagsField.text.split(/[ ,]+/).filter(t => t.length > 0), body: bodyArea.text,
            published_at: editor.publishedAt, saved_at: 0 })
    }
    function fill(j) {
        const x = JSON.parse(j)
        editor.d = x.d || ""; editor.publishedAt = x.published_at === undefined ? null : x.published_at
        titleField.text = x.title || ""; summaryField.text = x.summary || ""; imageField.text = x.image || ""
        tagsField.text = (x.hashtags || []).join(" "); bodyArea.text = x.body || ""
        editor.dirty = false; editor.showDrafts = false
        previewTimer.restart()
    }
    function startNew() { fill('{}'); writer.refresh() }
    /// A new article starting from text written elsewhere (the composer).
    function startWith(text) { startNew(); open(); if (text.length > 0) { bodyArea.text = text; editor.touched() } }
    function openDraft(d) { writer.open(d); open() }
    function editArticle(spec) { startNew(); writer.edit(spec); open() }
    onOpened: { writer.refresh(); titleField.forceActiveFocus() }
    // Unsaved typing is saved on close too.
    onClosed: if (dirty && (titleField.text.length > 0 || bodyArea.text.length > 0)) writer.save(draft())

    Writer {
        id: writer
        onLoaded: editor.fill(draftJson)
        onSaved: (d) => { editor.d = d; editor.dirty = false }
        onPublished: (spec) => { editor.dirty = false; editor.close(); editor.openArticle(spec) }
    }
    // Save a moment after you stop typing.
    Timer { id: saveTimer; interval: 1500; onTriggered: if (editor.dirty && titleField.text.trim().length > 0) writer.save(editor.draft()) }
    Timer { id: previewTimer; interval: 250; onTriggered: preview.blocks = JSON.parse(writer.preview(bodyArea.text) || "[]") }
    function touched() { dirty = true; saveTimer.restart() }

    background: Rectangle {
        // Neon's surfaces are glass; an editor needs a solid page.
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    contentItem: ColumnLayout {
        spacing: 0
        // Top bar.
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 14
            spacing: 10
            Text {
                textFormat: Text.PlainText
                text: editor.publishedAt ? "Edit article" : "New article"
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.titleSize - 6
                font.weight: Skin.titleWeight
            }
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: writer.error.length > 0 ? writer.error : writer.status
                color: writer.error.length > 0 ? Skin.dangerText : Skin.textMuted
                elide: Text.ElideRight
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
            component BarButton: Button {
                id: bb
                property bool primary: false
                contentItem: Text {
                    textFormat: Text.PlainText; text: bb.text; color: bb.primary ? Skin.onAccent : (bb.enabled ? Skin.text : Skin.textMuted)
                    font.family: Skin.bodyFont; font.pixelSize: 13; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 32; implicitWidth: Math.max(80, bb.contentItem.implicitWidth + 24); radius: Skin.pill > 0 ? 16 : 0
                    color: bb.primary && bb.enabled ? Skin.accent : "transparent"; border.width: bb.visualFocus ? 2 : 1
                    border.color: bb.visualFocus ? Skin.link : (bb.primary ? Skin.accent : Skin.line) }
            }
            BarButton { text: editor.showDrafts ? "Back to editor" : "Drafts"; onClicked: { editor.showDrafts = !editor.showDrafts; if (editor.showDrafts) writer.refresh() } }
            BarButton { text: "New"; visible: !editor.showDrafts; onClicked: editor.startNew() }
            BarButton {
                text: "Save draft to relays"
                visible: !editor.showDrafts
                enabled: !writer.busy && titleField.text.trim().length > 0
                onClicked: writer.saveToRelays(editor.draft())
                ToolTip.visible: hovered
                ToolTip.text: "Encrypted to you (NIP-37), so you can continue on another device."
            }
            BarButton {
                primary: true
                visible: !editor.showDrafts
                text: editor.confirmPublish ? "Confirm publish" : (editor.publishedAt ? "Update" : "Publish")
                enabled: !writer.busy && titleField.text.trim().length > 0 && bodyArea.text.trim().length > 0
                onClicked: {
                    if (!editor.confirmPublish) { editor.confirmPublish = true; confirmReset.restart(); return }
                    editor.confirmPublish = false
                    writer.publish(editor.draft())
                }
                Timer { id: confirmReset; interval: 4000; onTriggered: editor.confirmPublish = false }
            }
            IconButton { iconPath: "M6 6l12 12M18 6L6 18"; label: "Close"; onClicked: editor.close() }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        // Drafts list.
        ListView {
            id: draftList
            visible: editor.showDrafts
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: JSON.parse(writer.draftsJson || "[]")
            header: RowLayout {
                width: draftList.width
                Text {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true; Layout.margins: 16
                    text: draftList.count === 0 ? "No drafts on this computer." : "Drafts on this computer"
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                }
                BarButton { Layout.rightMargin: 16; text: "Get drafts from relays"; enabled: !writer.busy; onClicked: writer.fetchRemote() }
            }
            delegate: Rectangle {
                id: drow
                required property var modelData
                width: draftList.width
                height: 64
                color: dh.hovered ? Skin.surfaceRaised : "transparent"
                HoverHandler { id: dh; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: writer.open(drow.modelData.d) }
                RowLayout {
                    anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 12
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { Layout.fillWidth: true; text: drow.modelData.title || "Untitled"; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: Skin.bodySize; font.weight: Font.DemiBold }
                        Text {
                            textFormat: Text.PlainText; Layout.fillWidth: true; elide: Text.ElideRight; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                            text: (drow.modelData.published_at ? "Edits to a published article  ·  " : "") + "Saved " + new Date(drow.modelData.saved_at * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) }
                    }
                    IconButton { iconPath: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"; label: "Delete draft"; onClicked: writer.remove(drow.modelData.d) }
                }
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Skin.line; opacity: 0.6 }
            }
        }

        // Editor and preview.
        RowLayout {
            id: panes
            visible: !editor.showDrafts
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Two equal halves (implicit widths would let the fields win).
            ColumnLayout {
                Layout.fillHeight: true
                Layout.preferredWidth: (editor.width - 1) / 2 - 32
                Layout.maximumWidth: Layout.preferredWidth
                Layout.margins: 16
                spacing: 8
                component FormField: TextField {
                    Layout.fillWidth: true
                    color: Skin.text
                    placeholderTextColor: Skin.textMuted
                    font.family: Skin.bodyFont
                    selectByMouse: true
                    background: Rectangle { implicitHeight: 34; color: Skin.inset; radius: Skin.pill > 0 ? 10 : 2
                        border.width: parent.activeFocus ? 2 : 1; border.color: parent.activeFocus ? Skin.link : Skin.line }
                }
                FormField { id: titleField; placeholderText: "Title"; font.pixelSize: Skin.bodySize + 4; onTextEdited: { editor.touched() } }
                FormField { id: summaryField; placeholderText: "Summary (shown in feeds)"; onTextEdited: editor.touched() }
                RowLayout {
                    Layout.fillWidth: true
                    FormField { id: imageField; placeholderText: "Header image URL (https://…)"; onTextEdited: editor.touched() }
                    FormField { id: tagsField; placeholderText: "Hashtags (space separated)"; onTextEdited: editor.touched() }
                }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    TextArea {
                        id: bodyArea
                        placeholderText: "Write in Markdown…\n\n## Headings, **bold**, *italic*, [links](https://…), ![images](https://…), > quotes, `code`\nType @ to mention someone"
                        placeholderTextColor: Skin.textMuted
                        color: Skin.text
                        font.family: Skin.monoFont
                        font.pixelSize: Skin.bodySize - 1
                        wrapMode: TextArea.Wrap
                        selectByMouse: true
                        tabStopDistance: 28
                        onTextChanged: { if (activeFocus) editor.touched(); previewTimer.restart() }
                        background: Rectangle { color: Skin.inset; radius: Skin.pill > 0 ? 12 : 2
                            border.width: bodyArea.activeFocus ? 2 : 1; border.color: bodyArea.activeFocus ? Skin.link : Skin.line }
                        Accessible.name: "Article body (Markdown)"
                        Keys.onShortcutOverride: (e) => bodyMentions.override(e)
                        Keys.onPressed: (e) => bodyMentions.key(e)
                        MentionPopup { id: bodyMentions; editor: bodyArea; literal: true }
                    }
                }
                Text {
                    textFormat: Text.PlainText
                    text: {
                        const words = bodyArea.text.split(/\s+/).filter(w => w.length > 0).length
                        return words + " words  ·  " + Math.max(1, Math.round(words / 238)) + " min read" + (editor.dirty ? "  ·  unsaved" : "")
                    }
                    color: Skin.textMuted
                    font.family: Skin.bodyFont
                    font.pixelSize: 12
                }
            }
            Rectangle { Layout.fillHeight: true; Layout.preferredWidth: 1; color: Skin.line }

            // Preview: what readers will see.
            Flickable {
                id: preview
                property var blocks: []
                Layout.fillHeight: true
                Layout.preferredWidth: (editor.width - 1) / 2
                clip: true
                contentWidth: width
                contentHeight: pcol.implicitHeight + 48
                ScrollBar.vertical: ScrollBar {}
                ColumnLayout {
                    id: pcol
                    x: 28; y: 24
                    width: preview.width - 56
                    spacing: 12
                    Text { textFormat: Text.PlainText; Layout.fillWidth: true; text: "Preview"; color: Skin.accent; font.family: Skin.bodyFont; font.pixelSize: 11; font.weight: Font.DemiBold }
                    Text {
                        Layout.fillWidth: true
                        text: titleField.text.length > 0 ? titleField.text : "Untitled"
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Skin.text
                        font.family: Skin.displayFont
                        font.pixelSize: Skin.titleSize
                        font.weight: Skin.titleWeight
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: summaryField.text.length > 0
                        text: summaryField.text
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize + 1
                        font.italic: true
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: Skin.line }
                    Repeater {
                        model: preview.blocks
                        delegate: Text {
                            required property var modelData
                            Layout.fillWidth: true
                            textFormat: modelData.type === "image" ? Text.PlainText : Text.RichText
                            // Your own images: shown as a placeholder line (the
                            // reader loads them; the preview stays offline).
                            text: modelData.type === "image" ? "🖼  " + (modelData.alt || modelData.url) : modelData.html.split("#010203").join(Skin.link.toString())
                            color: modelData.type === "image" ? Skin.textMuted : Skin.text
                            linkColor: Skin.link
                            wrapMode: Text.Wrap
                            font.family: Skin.bodyFont
                            font.pixelSize: Skin.bodySize + 1
                            lineHeight: 1.3
                        }
                    }
                }
            }
        }
    }
}
