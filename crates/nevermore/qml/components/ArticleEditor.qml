import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import QtCore
import app.nevermore
import app.nevermore.editor

// Writing an article (NIP-23). Visual mode edits formatted text directly
// (it's Markdown underneath: that's what's saved and published); Markdown
// mode shows the source with the reader's view beside it. Saves to this
// computer as you type; "Save draft to relays" stores an encrypted copy
// (NIP-37) to continue elsewhere.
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

    Settings {
        id: prefs
        category: "articleEditor"
        property bool visual: true
        property bool details: true
    }

    property string d: ""
    property var publishedAt: null
    property bool dirty: false
    property bool showDrafts: false
    property bool confirmPublish: false
    // Why Publish can't go yet (cleared as you type).
    property string hint: ""
    // This article has things visual mode would change or drop (code
    // blocks, tables, raw HTML): it stays in Markdown.
    property bool needsMarkdown: false
    readonly property bool visual: prefs.visual && !needsMarkdown
    /// Whether visual mode keeps this Markdown intact (Qt's converter
    /// garbles fenced code next to tables and drops HTML).
    function visualSafe(md) {
        return !/(^|\n)[ \t]*(```|~~~)/.test(md)
            && !/(^|\n)[ \t]*\|.*\|[ \t]*(\n|$)/.test(md)
            && !/<(?!https?:\/\/|nostr:|mailto:)[A-Za-z!\/][^>]*>/.test(md)
    }

    /// The article as Markdown, from whichever editor is showing.
    function body() { return editor.visual ? visualArea.text : sourceArea.text }
    function setBody(md) { visualArea.text = md; sourceArea.text = md }

    function draft() {
        return JSON.stringify({ d: editor.d, title: titleField.text, summary: summaryField.text, image: imageField.text,
            hashtags: tagsField.text.split(/[ ,]+/).filter(t => t.length > 0), body: editor.body(),
            published_at: editor.publishedAt, saved_at: 0 })
    }
    function fill(j) {
        const x = JSON.parse(j)
        editor.d = x.d || ""; editor.publishedAt = x.published_at === undefined ? null : x.published_at
        titleField.text = x.title || ""; summaryField.text = x.summary || ""; imageField.text = x.image || ""
        tagsField.text = (x.hashtags || []).join(" ")
        editor.needsMarkdown = !visualSafe(x.body || ""); setBody(x.body || "")
        slugField.text = editor.d
        editor.dirty = false; editor.showDrafts = false
        previewTimer.restart(); countTimer.restart()
    }
    function startNew() { fill('{}'); writer.refresh() }
    /// A new article starting from text written elsewhere (the composer).
    function startWith(text) { startNew(); open(); if (text.length > 0) { setBody(text); editor.touched() } }
    function openDraft(d) { writer.open(d); open() }
    function editArticle(spec) { startNew(); writer.edit(spec); open() }
    onOpened: { writer.refresh(); titleField.forceActiveFocus() }
    // Unsaved typing is saved on close too.
    onClosed: if (dirty && (titleField.text.length > 0 || editor.body().length > 0)) writer.save(draft())

    function setVisual(on) {
        if (on && !visualSafe(sourceArea.text)) { editor.needsMarkdown = true; return }
        if (on) editor.needsMarkdown = false
        if (on === editor.visual) { prefs.visual = on; return }
        // Carry the text across: the other editor takes the current Markdown.
        if (on) visualArea.text = sourceArea.text; else sourceArea.text = visualArea.text
        prefs.visual = on
        previewTimer.restart()
        Qt.callLater(() => (on ? visualArea : sourceArea).forceActiveFocus())
    }

    /// A URL-safe address: lowercase letters, digits and dashes.
    function cleanSlug(s) {
        return s.toLowerCase().normalize("NFKD").replace(/[̀-ͯ]/g, "")
            .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 64)
    }
    function applySlug() {
        if (editor.publishedAt) { slugField.text = editor.d; return }
        const s = cleanSlug(slugField.text)
        slugField.text = s.length > 0 ? s : editor.d
        if (s.length === 0 || s === editor.d) return
        // The draft is kept under its address: move it to the new one.
        if (editor.d.length > 0) writer.remove(editor.d)
        editor.d = s
        editor.touched()
    }

    Writer {
        id: writer
        onLoaded: editor.fill(draftJson)
        onSaved: (d) => { if (editor.d !== d) { editor.d = d; if (!slugField.activeFocus) slugField.text = d }; editor.dirty = false }
        onPublished: (spec) => { editor.dirty = false; editor.close(); editor.openArticle(spec) }
        onUploaded: (url, purpose) => {
            if (purpose === "banner") { imageField.text = url; editor.touched(); return }
            if (editor.visual) rich.insertImage(url, "")
            else sourceArea.insert(sourceArea.cursorPosition, "\n![](" + url + ")\n")
            editor.touched()
        }
    }
    // Save a moment after you stop typing.
    Timer { id: saveTimer; interval: 1500; onTriggered: if (editor.dirty && titleField.text.trim().length > 0) writer.save(editor.draft()) }
    Timer { id: previewTimer; interval: 250; onTriggered: if (!editor.visual) preview.blocks = JSON.parse(writer.preview(sourceArea.text) || "[]") }
    // Reading the visual editor's Markdown takes a moment: count after typing stops.
    Timer {
        id: countTimer
        interval: 400
        property int words: 0
        onTriggered: words = editor.body().split(/\s+/).filter(w => w.length > 0).length
    }
    function touched() { dirty = true; hint = ""; saveTimer.restart(); countTimer.restart() }

    FileDialog {
        id: imagePicker
        property string purpose: "inline"
        title: purpose === "banner" ? "Choose a banner image" : "Add an image"
        nameFilters: ["Images (*.jpg *.jpeg *.png *.gif *.webp *.avif)", "All files (*)"]
        onAccepted: writer.upload(selectedFile.toString(), purpose)
    }
    function pickImage(purpose) { imagePicker.purpose = purpose; imagePicker.open() }

    RichEditor {
        id: rich
        document: visualArea.textDocument
        selectionStart: visualArea.selectionStart
        selectionEnd: visualArea.selectionEnd
        linkColor: Skin.link
        onEdited: editor.touched()
    }

    background: Rectangle {
        // Neon's surfaces are glass; an editor needs a solid page.
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    component BarButton: Button {
        id: bb
        property bool primary: false
        contentItem: Text {
            textFormat: Text.PlainText; text: bb.text; color: bb.primary && bb.enabled && bb.ready ? Skin.onAccent : (bb.enabled ? Skin.text : Skin.textMuted)
            font.family: Skin.bodyFont; font.pixelSize: 13; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        // `ready` false: shown plainly (a primary button that can't do its
        // job yet shouldn't look highlighted).
        property bool ready: true
        background: Rectangle { implicitHeight: 32; implicitWidth: Math.max(80, bb.contentItem.implicitWidth + 24); radius: Skin.pill > 0 ? 16 : 0
            color: bb.primary && bb.enabled && bb.ready ? Skin.accent : (bb.hovered && bb.enabled ? Skin.surfaceRaised : "transparent")
            border.width: bb.visualFocus ? 2 : 1
            border.color: bb.visualFocus ? Skin.link : (bb.primary && bb.enabled && bb.ready ? Skin.accent : Skin.line) }
    }
    component FormField: TextField {
        Layout.fillWidth: true
        color: Skin.text
        placeholderTextColor: Skin.textMuted
        font.family: Skin.bodyFont
        selectByMouse: true
        background: Rectangle { implicitHeight: 34; color: Skin.inset; radius: Skin.pill > 0 ? 10 : 2
            border.width: parent.activeFocus ? 2 : 1; border.color: parent.activeFocus ? Skin.link : Skin.line }
    }
    // A formatting button: a short label, on while the selection has it.
    component FormatButton: AbstractButton {
        id: fb
        property string label: ""
        property string tip: ""
        property bool on: false
        property bool bold: false
        property bool italic: false
        property bool strike: false
        property bool mono: false
        implicitWidth: Math.max(32, fl.implicitWidth + 14)
        implicitHeight: 30
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        Accessible.name: tip
        ToolTip.visible: hovered && tip.length > 0
        ToolTip.text: tip
        ToolTip.delay: 500
        background: Rectangle {
            radius: 6
            color: fb.on ? Qt.alpha(Skin.accent, 0.25) : (fb.hovered ? Skin.surfaceRaised : "transparent")
            border.width: fb.visualFocus ? 2 : 0; border.color: Skin.link
        }
        contentItem: Text {
            id: fl
            textFormat: Text.PlainText
            text: fb.label
            color: fb.on ? Skin.text : Skin.textMuted
            font.family: fb.mono ? Skin.monoFont : Skin.bodyFont
            font.pixelSize: 14
            font.bold: fb.bold
            font.italic: fb.italic
            font.strikeout: fb.strike
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        }
    }
    component Divider: Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 18; color: Skin.line }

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
                text: editor.hint.length > 0 ? editor.hint : writer.error.length > 0 ? writer.error : writer.status
                color: editor.hint.length > 0 || writer.error.length > 0 ? Skin.dangerText : Skin.textMuted
                elide: Text.ElideRight
                font.family: Skin.bodyFont
                font.pixelSize: 12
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
                enabled: !writer.busy
                ready: titleField.text.trim().length > 0 && countTimer.words > 0
                onClicked: {
                    // Not ready: say what's missing instead of doing nothing.
                    if (titleField.text.trim().length === 0) { editor.hint = "Add a title before publishing"; titleField.forceActiveFocus(); return }
                    if (countTimer.words === 0) { editor.hint = "Write something before publishing"; (editor.visual ? visualArea : sourceArea).forceActiveFocus(); return }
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
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: writer.open(drow.modelData.d) }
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

        // The article: details, then the text.
        ColumnLayout {
            id: page
            visible: !editor.showDrafts
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 14
            spacing: 8
            // Visual mode reads like the article; Markdown mode uses the width for source and preview.
            readonly property real column: Math.min(860, editor.width - 48)

            ColumnLayout {
                Layout.preferredWidth: page.column
                Layout.maximumWidth: page.column
                Layout.alignment: Qt.AlignHCenter
                spacing: 8

                // Banner.
                Item {
                    visible: prefs.details
                    Layout.fillWidth: true
                    Layout.preferredHeight: imageField.text.length > 0 ? 150 : 0
                    clip: true
                    Image {
                        id: bannerImage
                        anchors.fill: parent
                        // Your own article's picture.
                        source: imageField.text.startsWith("https://") || imageField.text.startsWith("http://") ? imageField.text : ""
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        sourceSize.width: 1200
                    }
                    Rectangle { anchors.fill: parent; color: "transparent"; radius: Skin.radius / 2; border.width: 1; border.color: Skin.line }
                    Text {
                        anchors.centerIn: parent
                        visible: bannerImage.status === Image.Error
                        textFormat: Text.PlainText
                        text: "This picture couldn't be loaded"
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                    }
                }
                RowLayout {
                    visible: prefs.details
                    Layout.fillWidth: true
                    spacing: 8
                    FormField { id: imageField; placeholderText: "Banner image URL (https://…), or upload one"; onTextEdited: editor.touched()
                        Accessible.name: "Banner image URL" }
                    BarButton { text: writer.busy ? "Uploading…" : "Upload"; enabled: !writer.busy; onClicked: editor.pickImage("banner") }
                    BarButton { text: "Remove"; visible: imageField.text.length > 0; onClicked: { imageField.text = ""; editor.touched() } }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    TextField {
                        id: titleField
                        Layout.fillWidth: true
                        placeholderText: "Title"
                        placeholderTextColor: Skin.textMuted
                        color: Skin.text
                        font.family: Skin.displayFont
                        font.pixelSize: Skin.titleSize
                        font.weight: Skin.titleWeight
                        selectByMouse: true
                        background: Item { implicitHeight: 52 }
                        onTextEdited: editor.touched()
                        Keys.onReturnPressed: (editor.visual ? visualArea : sourceArea).forceActiveFocus()
                        Accessible.name: "Title"
                        SpellCheck { id: titleSpell; editor: titleField }
                        ContextMenu.menu: titleSpell.menu
                        ContextMenu.onRequested: (p) => titleSpell.prepare(p)
                    }
                    BarButton {
                        text: prefs.details ? "Hide details" : "Details"
                        onClicked: prefs.details = !prefs.details
                        ToolTip.visible: hovered
                        ToolTip.text: "Banner, summary, address and hashtags"
                    }
                }
                FormField { id: summaryField; visible: prefs.details; placeholderText: "Summary (shown in feeds and link previews)"; onTextEdited: editor.touched()
                    Accessible.name: "Summary" }
                RowLayout {
                    visible: prefs.details
                    Layout.fillWidth: true
                    spacing: 8
                    FormField {
                        id: slugField
                        Layout.preferredWidth: 1
                        placeholderText: "Address (slug): made from the title"
                        enabled: !editor.publishedAt
                        onEditingFinished: editor.applySlug()
                        Accessible.name: "Address, also called slug"
                        ToolTip.visible: hovered
                        ToolTip.delay: 500
                        ToolTip.text: editor.publishedAt ? "A published article keeps its address: changing it would publish a separate article."
                                                         : "The article's address (d tag). Letters, digits and dashes."
                    }
                    FormField { id: tagsField; Layout.preferredWidth: 1; placeholderText: "Hashtags (space separated)"; onTextEdited: editor.touched()
                        Accessible.name: "Hashtags" }
                }

                // Mode and formatting.
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    spacing: 2
                    Chip { text: "Visual"; checked: editor.visual; autoExclusive: false; onClicked: { checked = Qt.binding(() => editor.visual); editor.setVisual(true) } }
                    Chip { text: "Markdown"; checked: !editor.visual; autoExclusive: false; onClicked: { checked = Qt.binding(() => !editor.visual); editor.setVisual(false) } }
                    Item { Layout.preferredWidth: 8 }
                    RowLayout {
                        visible: editor.visual
                        spacing: 2
                        FormatButton { label: "B"; bold: true; tip: "Bold (Ctrl+B)"; on: rich.bold; onClicked: rich.toggleBold() }
                        FormatButton { label: "I"; italic: true; tip: "Italic (Ctrl+I)"; on: rich.italic; onClicked: rich.toggleItalic() }
                        FormatButton { label: "S"; strike: true; tip: "Strikethrough"; on: rich.strike; onClicked: rich.toggleStrike() }
                        FormatButton { label: "</>"; mono: true; tip: "Code"; on: rich.code; onClicked: rich.toggleCode() }
                        Divider {}
                        FormatButton { label: "H1"; tip: "Heading"; on: rich.heading === 1; onClicked: rich.setHeading(rich.heading === 1 ? 0 : 1) }
                        FormatButton { label: "H2"; tip: "Subheading"; on: rich.heading === 2; onClicked: rich.setHeading(rich.heading === 2 ? 0 : 2) }
                        FormatButton { label: "H3"; tip: "Small heading"; on: rich.heading === 3; onClicked: rich.setHeading(rich.heading === 3 ? 0 : 3) }
                        Divider {}
                        FormatButton { label: "•"; tip: "Bulleted list"; on: rich.bulletList; onClicked: rich.toggleBulletList() }
                        FormatButton { label: "1."; tip: "Numbered list"; on: rich.numberedList; onClicked: rich.toggleNumberedList() }
                        FormatButton { label: "❝"; tip: "Quote"; on: rich.quote; onClicked: rich.toggleQuote() }
                        Divider {}
                        FormatButton { label: "Link"; tip: rich.link.length > 0 ? "Edit the link" : "Add a link"; on: rich.link.length > 0; onClicked: linkDialog.ask() }
                    }
                    FormatButton { label: "Image"; tip: "Upload an image into the article (or paste one)"; enabled: !writer.busy; onClicked: editor.pickImage("inline") }
                    Text {
                        visible: editor.needsMarkdown
                        Layout.leftMargin: 6
                        textFormat: Text.PlainText
                        text: "Code blocks, tables or HTML: editing in Markdown so they stay as written"
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                        Layout.maximumWidth: 380
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        textFormat: Text.PlainText
                        text: countTimer.words + " words  ·  " + Math.max(1, Math.round(countTimer.words / 238)) + " min read" + (editor.dirty ? "  ·  unsaved" : "")
                        color: Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: 12
                    }
                }
            }

            // Visual: the formatted text.
            ScrollView {
                visible: editor.visual
                Layout.preferredWidth: page.column
                Layout.maximumWidth: page.column
                Layout.alignment: Qt.AlignHCenter
                Layout.fillHeight: true
                Layout.bottomMargin: 16
                TextArea {
                    id: visualArea
                    textFormat: TextEdit.MarkdownText
                    placeholderText: "Write your article…\n\nSelect text to format it with the buttons above. Type @ to mention someone; paste or upload images."
                    placeholderTextColor: Skin.textMuted
                    color: Skin.text
                    selectedTextColor: Skin.onAccent
                    selectionColor: Skin.accent
                    font.family: Skin.bodyFont
                    font.pixelSize: Skin.bodySize + 2
                    wrapMode: TextArea.Wrap
                    selectByMouse: true
                    cursorDelegate: Caret { textArea: visualArea }
                    persistentSelection: true
                    leftPadding: 18; rightPadding: 18; topPadding: 14; bottomPadding: 14
                    onTextChanged: if (activeFocus) editor.touched()
                    background: Rectangle { color: Skin.inset; radius: Skin.pill > 0 ? 12 : 2
                        border.width: visualArea.activeFocus ? 2 : 1; border.color: visualArea.activeFocus ? Skin.link : Skin.line }
                    Accessible.name: "Article body"
                    Keys.onShortcutOverride: (e) => {
                        visualMentions.override(e)
                        if ((e.modifiers & Qt.ControlModifier) && (e.key === Qt.Key_B || e.key === Qt.Key_I)) e.accepted = true
                    }
                    Keys.onPressed: (e) => {
                        if (visualMentions.key(e)) return
                        if (e.modifiers & Qt.ControlModifier) {
                            if (e.key === Qt.Key_B) { rich.toggleBold(); e.accepted = true; return }
                            if (e.key === Qt.Key_I) { rich.toggleItalic(); e.accepted = true; return }
                        }
                        if (e.matches(StandardKey.Paste) && writer.pasteImage("inline")) e.accepted = true
                    }
                    MentionPopup { id: visualMentions; editor: visualArea; literal: true }
                    SpellCheck {
                        id: visualSpell
                        editor: visualArea
                        pasteWith: () => { if (!writer.pasteImage("inline")) visualArea.paste() }
                    }
                    ContextMenu.menu: visualSpell.menu
                    ContextMenu.onRequested: (p) => visualSpell.prepare(p)
                }
            }

            // Markdown: source and preview, side by side.
            RowLayout {
                visible: !editor.visual
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 0
                ScrollView {
                    Layout.fillHeight: true
                    Layout.preferredWidth: (editor.width - 1) / 2 - 32
                    Layout.maximumWidth: Layout.preferredWidth
                    Layout.leftMargin: 16
                    Layout.rightMargin: 16
                    Layout.bottomMargin: 16
                    TextArea {
                        id: sourceArea
                        placeholderText: "Write in Markdown…\n\n## Headings, **bold**, *italic*, [links](https://…), ![images](https://…), > quotes, `code`\nType @ to mention someone"
                        placeholderTextColor: Skin.textMuted
                        color: Skin.text
                        font.family: Skin.monoFont
                        font.pixelSize: Skin.bodySize - 1
                        wrapMode: TextArea.Wrap
                        selectByMouse: true
                        cursorDelegate: Caret { textArea: sourceArea }
                        tabStopDistance: 28
                        onTextChanged: { if (activeFocus) editor.touched(); previewTimer.restart() }
                        background: Rectangle { color: Skin.inset; radius: Skin.pill > 0 ? 12 : 2
                            border.width: sourceArea.activeFocus ? 2 : 1; border.color: sourceArea.activeFocus ? Skin.link : Skin.line }
                        Accessible.name: "Article body (Markdown)"
                        Keys.onShortcutOverride: (e) => sourceMentions.override(e)
                        Keys.onPressed: (e) => {
                            if (sourceMentions.key(e)) return
                            if (e.matches(StandardKey.Paste) && writer.pasteImage("inline")) e.accepted = true
                        }
                        MentionPopup { id: sourceMentions; editor: sourceArea; literal: true }
                        SpellCheck {
                            id: sourceSpell
                            editor: sourceArea
                            pasteWith: () => { if (!writer.pasteImage("inline")) sourceArea.paste() }
                        }
                        ContextMenu.menu: sourceSpell.menu
                        ContextMenu.onRequested: (p) => sourceSpell.prepare(p)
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
                        x: 28; y: 8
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
                                // Images: a placeholder line (the reader loads them).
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

    // Add, change or remove the link on the selection (visual mode).
    Popup {
        id: linkDialog
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(460, parent.width - 48)
        modal: true
        focus: true
        padding: 18
        function ask() {
            urlField.text = rich.link
            linkText.text = rich.selectedText()
            open()
        }
        onOpened: urlField.forceActiveFocus()
        background: Rectangle { color: Skin.surface; radius: Skin.radius; border.width: Skin.borderWidth; border.color: Skin.lineActive }
        contentItem: ColumnLayout {
            spacing: 10
            Text { textFormat: Text.PlainText; text: rich.link.length > 0 ? "Edit link" : "Add a link"; color: Skin.text
                font.family: Skin.displayFont; font.pixelSize: Skin.titleSize - 8; font.weight: Skin.titleWeight }
            Text { id: linkText; textFormat: Text.PlainText; Layout.fillWidth: true; visible: text.length > 0; elide: Text.ElideRight
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            FormField {
                id: urlField
                placeholderText: "https://… or nostr:…"
                onAccepted: apply.clicked()
                Accessible.name: "Link address"
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 8
                BarButton { text: "Remove link"; visible: rich.link.length > 0; onClicked: { rich.setLink(""); linkDialog.close() } }
                BarButton { text: "Cancel"; onClicked: linkDialog.close() }
                BarButton {
                    id: apply
                    primary: true
                    text: "Apply"
                    enabled: /^(https?:\/\/|nostr:)\S+$/.test(urlField.text.trim())
                    onClicked: { if (enabled) { rich.setLink(urlField.text.trim()); linkDialog.close(); visualArea.forceActiveFocus() } }
                }
            }
        }
    }
}
