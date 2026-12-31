import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Build, edit or import a column. Sources say what to fetch; filters say
// what to keep. The form round-trips through Rust (Decks.formFor/saveForm),
// which validates it.
Popup {
    id: builder
    property string columnId: ""        // empty = new column
    property var form: ({ sources: [] })
    property string error: ""
    property int tab: 0                 // 0 = build, 1 = import
    property string preset: "notes"
    readonly property bool editing: columnId.length > 0
    readonly property var preview: Decks.importJson.length > 0 ? JSON.parse(Decks.importJson) : null

    function create() { columnId = ""; tab = 0; usePreset("notes"); importLink.text = ""; explanation = ""; askField.text = ""; open() }
    function edit(id) { columnId = id; tab = 0; given = ""; givenAbout = ""; error = ""; explanation = ""; askField.text = ""; form = JSON.parse(Decks.formFor(id)); open() }
    function startImport(link) { columnId = ""; tab = 1; importLink.text = link || ""; open(); if (link) Decks.previewImport(link) }
    onTabChanged: if (tab === 1) Decks.loadShared()
    readonly property var shared: Decks.sharedJson.length > 0 ? JSON.parse(Decks.sharedJson) : []
    function usePreset(p) { preset = p; error = ""; form = JSON.parse(Decks.presetForm(p)); given = form.title || ""; givenAbout = form.description || "" }
    // Changes that show or hide parts of the form re-render it; typing just
    // writes into the form object.
    function update(change) { const f = JSON.parse(JSON.stringify(form)); change(f); form = f }
    function hasKinds(src, kinds) { return kinds.every(k => src.kinds.indexOf(k) >= 0) }
    function toggleKinds(i, kinds, on) {
        update(f => {
            const s = f.sources[i]
            s.kinds = s.kinds.filter(k => kinds.indexOf(k) < 0)
            if (on) s.kinds = s.kinds.concat(kinds)
        })
    }

    readonly property var kindChoices: [
        { label: "Notes", kinds: [1] },
        { label: "Reposts", kinds: [6, 16] },
        { label: "Comments", kinds: [1111] },
        { label: "Articles", kinds: [30023] },
        { label: "Pictures", kinds: [20] },
        { label: "Videos", kinds: [21, 22, 34235, 34236] },
        { label: "Highlights", kinds: [9802] }
    ]
    readonly property var whoChoices: [
        { key: "follows", label: "People I follow" },
        { key: "trustr", label: "People TrustR trusts" },
        { key: "ranking", label: "A published ranking" },
        { key: "people", label: "Specific people" },
        { key: "list", label: "A follow set or follow pack" },
        { key: "everyone", label: "Everyone" },
        { key: "mentions", label: "Posts that mention me" },
        { key: "me", label: "Just me" },
        { key: "dvm", label: "A discovery service (DVM)" }
    ]
    readonly property var dvms: { try { return JSON.parse(Decks.dvmsJson || "[]") } catch (e) { return [] } }
    /// A name you didn't type: picking a ranking may replace it.
    property string given: ""
    property string givenAbout: ""
    /// {error, rankings}, or null while looking.
    readonly property var published: { try { return JSON.parse(Decks.rankingsJson) } catch (e) { return null } }
    property string rankingWords: ""
    readonly property var rankings: {
        const w = rankingWords.trim().toLowerCase()
        return (published ? published.rankings : []).filter(r => (r.title + " " + r.by.name).toLowerCase().indexOf(w) >= 0)
    }
    function rankingOf(id) { return (published ? published.rankings : []).filter(r => r.id === id)[0] || null }
    function pickRanking(i, r) {
        update(f => {
            f.sources[i].ranking = r.id
            // A ranking of notes has an order of its own.
            f.sort = r.notes ? "top" : "recent"
            const name = (f.title || "").trim()
            if (name.length === 0 || name === given) { f.title = r.title; given = r.title }
            if ((f.description || "").trim() === givenAbout) {
                givenAbout = (r.mine ? "Your ranking, " : "Ranked by " + r.by.name + ", ") + new Date(r.at * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
                f.description = givenAbout
            }
        })
        Decks.pickRanking(r.id)
    }
    readonly property bool byRanking: (form.sources || []).some(s => {
        const r = s.who === "ranking" ? rankingOf(s.ranking) : null
        return !!r && r.notes
    })
    readonly property var presets: [
        { key: "notes", label: "Notes" }, { key: "beyond", label: "Beyond my follows" }, { key: "hashtag", label: "Hashtag" }, { key: "people", label: "People" },
        { key: "list", label: "List or pack" }, { key: "search", label: "Search" }, { key: "pow", label: "Proof of work" },
        { key: "conversations", label: "Conversations" }, { key: "articles", label: "Articles" },
        { key: "notifications", label: "Notifications" }
    ]

    property string explanation: ""
    /// Open the builder and ask the assistant for a column.
    function describe(request) { create(); askField.text = request; ask() }
    function ask() {
        const q = askField.text.trim()
        if (q.length === 0 || Decks.thinking) return
        error = ""; explanation = ""
        Decks.compile(q, editing ? JSON.stringify(form) : "")
    }
    Connections {
        target: Decks
        enabled: builder.opened
        function onCompiled(formJson, why) { builder.form = JSON.parse(formJson); builder.explanation = why; builder.preset = "" }
        function onFormError(message) { builder.error = message }
        function onFormSaved() { builder.close() }
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(640, parent.width - 48)
    height: Math.min(implicitHeight, parent.height - 48)
    modal: true
    focus: true
    padding: 0
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    component Label: Text {
        textFormat: Text.PlainText
        Layout.fillWidth: true
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 12
        wrapMode: Text.Wrap
    }
    component Action: Button {
        id: a
        property bool primary: false
        contentItem: Text {
            textFormat: Text.PlainText; text: a.text; color: a.primary ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        background: Rectangle { implicitHeight: 34; implicitWidth: 96; radius: Skin.pill > 0 ? 17 : 0
            color: a.primary ? (a.enabled ? Skin.accent : Skin.surfaceRaised) : "transparent"
            border.width: a.visualFocus ? 2 : 1; border.color: a.visualFocus ? Skin.link : (a.primary ? Skin.accent : Skin.line) }
    }
    component Picker: ComboBox {
        id: p
        implicitHeight: 34
        font.family: Skin.bodyFont
        font.pixelSize: 13
        contentItem: Text { textFormat: Text.PlainText; leftPadding: 10; text: p.displayText; color: Skin.text; font: p.font; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight }
        background: Rectangle { color: Skin.inset; radius: Skin.radius / 3; border.width: p.visualFocus ? 2 : 1; border.color: p.visualFocus ? Skin.link : Skin.line }
    }

    contentItem: ColumnLayout {
        spacing: 0
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 16
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: builder.editing ? "Edit column" : "New column"
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.titleSize - 6
                font.weight: Skin.titleWeight
                Accessible.role: Accessible.Heading
            }
            Chip { visible: !builder.editing; text: "Build"; checked: builder.tab === 0; onClicked: builder.tab = 0; autoExclusive: true }
            Chip { visible: !builder.editing; text: "Import"; checked: builder.tab === 1; onClicked: builder.tab = 1; autoExclusive: true }
            IconButton { iconPath: Icons.close; label: "Close"; onClicked: builder.close() }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        // ---------------------------------------------------------- Build
        ScrollView {
            id: scroll
            visible: builder.tab === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: buildBody.implicitHeight + 32
            clip: true
            contentWidth: availableWidth
            // The form sits 16 px in on every side, so count both margins.
            contentHeight: buildBody.implicitHeight + 32

            ColumnLayout {
                id: buildBody
                width: scroll.availableWidth - 32
                x: 16
                y: 16
                spacing: 10

                // Say it: the assistant fills in the form below; you review it.
                RowLayout {
                    visible: Decks.assistant.length > 0
                    Layout.fillWidth: true
                    spacing: 8
                    Field {
                        id: askField
                        Layout.fillWidth: true
                        placeholderText: builder.editing ? "✦ Change it: “no memes”, “add Mara”, “only with pictures”…"
                                                         : "✦ Describe it: “Rust devs talking about relays, no replies”"
                        enabled: !Decks.thinking
                        onAccepted: builder.ask()
                    }
                    Action {
                        text: Decks.thinking ? "Thinking…" : (builder.editing ? "Change" : "Build")
                        enabled: !Decks.thinking && askField.text.trim().length > 0
                        onClicked: builder.ask()
                    }
                }
                Label {
                    textFormat: Text.PlainText
                    visible: Decks.thinking || builder.explanation.length > 0
                    text: Decks.thinking ? Decks.assistant + " is building the column. Nothing is saved or posted until you press Save."
                                         : "✦ " + builder.explanation + " Check it below, then save."
                    color: Decks.thinking ? Skin.textMuted : Skin.text
                }
                Label { textFormat: Text.PlainText; visible: !builder.editing; text: "Start from" }
                Flow {
                    visible: !builder.editing
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: builder.presets
                        Chip {
                            required property var modelData
                            text: modelData.label
                            checked: builder.preset === modelData.key
                            onClicked: builder.usePreset(modelData.key)
                        }
                    }
                }

                Label { textFormat: Text.PlainText; visible: !builder.editing; text: "Or add a widget" }
                Flow {
                    visible: !builder.editing
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: Widgets.kinds
                        Chip {
                            required property var modelData
                            text: modelData.title
                            onClicked: { Decks.addBuiltin("widget:" + modelData.key, modelData.title, modelData.subtitle); builder.close() }
                        }
                    }
                }

                Field {
                    Layout.fillWidth: true
                    placeholderText: "Column name"
                    text: builder.form.title || ""
                    onTextEdited: builder.form.title = text
                }
                Field {
                    Layout.fillWidth: true
                    placeholderText: "Description (optional)"
                    text: builder.form.description || ""
                    onTextEdited: builder.form.description = text
                }

                Text {
                    textFormat: Text.PlainText
                    Layout.topMargin: 6
                    text: builder.form.sources.length > 1 ? "Sources (posts from any of these)" : "Source"
                    color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 15
                }
                Repeater {
                    model: builder.form.sources.length
                    Rectangle {
                        id: srcBox
                        required property int index
                        readonly property var src: builder.form.sources[index]
                        Layout.fillWidth: true
                        implicitHeight: srcCol.implicitHeight + 24
                        color: "transparent"
                        radius: Skin.radius / 2
                        border.width: 1
                        border.color: Skin.line

                        ColumnLayout {
                            id: srcCol
                            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
                            spacing: 8

                            // A source the form can't edit (from an imported column).
                            RowLayout {
                                visible: !!srcBox.src.raw
                                Layout.fillWidth: true
                                Text {
                                    textFormat: Text.PlainText; Layout.fillWidth: true; text: srcBox.src.summary || ""; wrapMode: Text.Wrap
                                    color: Skin.text; font.family: Skin.monoFont; font.pixelSize: 12 }
                            }

                            RowLayout {
                                visible: !srcBox.src.raw
                                Layout.fillWidth: true
                                spacing: 8
                                Picker {
                                    Layout.fillWidth: true
                                    model: builder.whoChoices
                                    textRole: "label"
                                    currentIndex: Math.max(0, builder.whoChoices.findIndex(w => w.key === (srcBox.src.who || "follows")))
                                    onActivated: (i) => builder.update(f => f.sources[srcBox.index].who = builder.whoChoices[i].key)
                                    Accessible.name: "Whose posts"
                                }
                                Picker {
                                    visible: srcBox.src.who !== "dvm"
                                    Layout.preferredWidth: 130
                                    model: ["Any time", "Last day", "Last week", "Last month"]
                                    readonly property var values: ["", "1d", "7d", "30d"]
                                    currentIndex: Math.max(0, values.indexOf(srcBox.src.since || ""))
                                    onActivated: (i) => builder.form.sources[srcBox.index].since = values[i]
                                    Accessible.name: "How far back"
                                }
                            }
                            Text {
                                visible: !srcBox.src.raw && srcBox.src.who === "trustr"
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                                color: Skin.textMuted
                                font.family: Skin.bodyFont
                                font.pixelSize: 12
                                readonly property bool on: Actions.trustrJson.length > 0 && JSON.parse(Actions.trustrJson).on === true
                                text: on ? "People you don't follow yet." : "People you don't follow yet. Turn on TrustR first, in Settings › Web of trust."
                            }
                            TextArea {
                                id: peopleBox
                                cursorDelegate: Caret { textArea: peopleBox }
                                visible: !srcBox.src.raw && srcBox.src.who === "people"
                                Layout.fillWidth: true
                                Layout.preferredHeight: 64
                                placeholderText: "npubs, one per line"
                                placeholderTextColor: Skin.textMuted
                                text: srcBox.src.people || ""
                                onTextChanged: if (activeFocus) builder.form.sources[srcBox.index].people = text
                                color: Skin.text
                                font.family: Skin.monoFont
                                font.pixelSize: 12
                                wrapMode: TextEdit.WrapAnywhere
                                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3; border.width: 1; border.color: Skin.line }
                                Accessible.name: "People"
                            }
                            ColumnLayout {
                                id: rankingBox
                                readonly property string chosen: srcBox.src.ranking || ""
                                visible: !srcBox.src.raw && srcBox.src.who === "ranking"
                                Layout.fillWidth: true
                                spacing: 6
                                Component.onCompleted: if (visible) Decks.loadRankings()
                                onVisibleChanged: if (visible) Decks.loadRankings()
                                Field {
                                    Layout.fillWidth: true
                                    visible: !!builder.published && builder.published.rankings.length > 8
                                    placeholderText: "Find by title or person"
                                    text: builder.rankingWords
                                    onTextEdited: builder.rankingWords = text
                                }
                                Text {
                                    Layout.fillWidth: true
                                    visible: text.length > 0
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                    color: builder.published && builder.published.error ? Skin.danger : Skin.textMuted
                                    font.family: Skin.bodyFont
                                    font.pixelSize: 12
                                    text: !builder.published ? "Looking for rankings…"
                                        : builder.published.error ? builder.published.error
                                        : builder.rankings.length === 0 ? "None found."
                                        : rankingBox.chosen && !builder.rankingOf(rankingBox.chosen) ? "The one this column uses isn't listed anymore."
                                        : ""
                                }
                                ListView {
                                    id: rankingList
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.min(contentHeight, 232)
                                    visible: count > 0
                                    clip: true
                                    spacing: 2
                                    boundsBehavior: Flickable.StopAtBounds
                                    model: builder.rankings
                                    ScrollBar.vertical: ScrollBar { }
                                    delegate: AbstractButton {
                                        id: rk
                                        required property var modelData
                                        readonly property bool picked: rankingBox.chosen === modelData.id
                                        readonly property string about: (modelData.mine ? "You" : modelData.by.name)
                                            + " · " + modelData.size.toLocaleString(Qt.locale(), "f", 0) + (modelData.notes ? " notes" : " people")
                                            + " · " + new Date(modelData.at * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
                                        width: rankingList.width
                                        padding: 8
                                        Accessible.role: Accessible.RadioButton
                                        Accessible.checked: picked
                                        Accessible.name: modelData.title + ", " + about
                                        onClicked: builder.pickRanking(srcBox.index, modelData)
                                        background: Rectangle {
                                            color: rk.picked || rk.hovered ? Skin.surfaceRaised : "transparent"
                                            radius: Skin.radius / 3
                                            border.width: rk.visualFocus ? 2 : rk.picked ? 1 : 0
                                            border.color: rk.visualFocus ? Skin.link : Skin.accent
                                        }
                                        contentItem: RowLayout {
                                            spacing: 8
                                            Avatar { size: 28; url: rk.modelData.by.picture; shape: rk.modelData.by.shape; name: rk.modelData.by.name; allowed: rk.modelData.mine || MediaPrefs.strangerMedia }
                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 1
                                                Text { Layout.fillWidth: true; text: rk.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight
                                                    color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13; font.weight: Font.DemiBold }
                                                Text { Layout.fillWidth: true; text: rk.about; textFormat: Text.PlainText; elide: Text.ElideRight
                                                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                                            }
                                        }
                                    }
                                }
                            }
                            ColumnLayout {
                                visible: !srcBox.src.raw && srcBox.src.who === "dvm"
                                Layout.fillWidth: true
                                spacing: 6
                                Component.onCompleted: if (visible && builder.dvms.length === 0) Decks.loadDvms()
                                onVisibleChanged: if (visible && builder.dvms.length === 0) Decks.loadDvms()
                                Text {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                    color: Skin.textMuted
                                    font.family: Skin.bodyFont
                                    font.pixelSize: 12
                                    text: builder.dvms.length === 0
                                        ? "Looking for discovery services… or paste one's npub below."
                                        : "A discovery service picks notes for you. Each time, Nevermore asks with a throwaway key, so it doesn't learn who you are."
                                }
                                Flow {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Repeater {
                                        model: builder.dvms.slice(0, 12)
                                        Chip {
                                            required property var modelData
                                            text: modelData.name + (modelData.followed_by > 0 ? " · " + modelData.followed_by + " you follow" : "")
                                            checked: (srcBox.src.dvm || "") === modelData.npub
                                            onClicked: builder.update(f => f.sources[srcBox.index].dvm = modelData.npub)
                                            ToolTip.visible: hovered && modelData.about.length > 0
                                            ToolTip.text: modelData.about
                                        }
                                    }
                                }
                                Field {
                                    Layout.fillWidth: true
                                    mono: true
                                    placeholderText: "npub1… of a discovery service"
                                    text: srcBox.src.dvm || ""
                                    onTextEdited: builder.form.sources[srcBox.index].dvm = text
                                }
                            }
                            Field {
                                visible: !srcBox.src.raw && srcBox.src.who === "list"
                                Layout.fillWidth: true
                                mono: true
                                placeholderText: "naddr1… of a follow set or follow pack"
                                text: srcBox.src.list || ""
                                onTextEdited: builder.form.sources[srcBox.index].list = text
                            }
                            Flow {
                                visible: !srcBox.src.raw
                                Layout.fillWidth: true
                                spacing: 6
                                Repeater {
                                    model: builder.kindChoices
                                    Chip {
                                        required property var modelData
                                        text: modelData.label
                                        checked: builder.hasKinds(srcBox.src, modelData.kinds)
                                        onClicked: builder.toggleKinds(srcBox.index, modelData.kinds, checked)
                                    }
                                }
                            }
                            RowLayout {
                                visible: !srcBox.src.raw && srcBox.src.who !== "dvm"
                                Layout.fillWidth: true
                                spacing: 8
                                Field {
                                    Layout.fillWidth: true
                                    placeholderText: "Hashtags, e.g. nostr, rust"
                                    text: srcBox.src.hashtags || ""
                                    onTextEdited: builder.form.sources[srcBox.index].hashtags = text
                                }
                                Field {
                                    Layout.fillWidth: true
                                    placeholderText: "Search words (search relays)"
                                    text: srcBox.src.search || ""
                                    onTextEdited: builder.form.sources[srcBox.index].search = text
                                }
                            }
                            Field {
                                visible: !srcBox.src.raw && srcBox.src.who !== "dvm"
                                Layout.fillWidth: true
                                mono: true
                                placeholderText: "Only from this relay (optional, wss://…)"
                                text: srcBox.src.relay || ""
                                onTextEdited: builder.form.sources[srcBox.index].relay = text
                            }
                            Action {
                                visible: builder.form.sources.length > 1
                                Layout.alignment: Qt.AlignRight
                                text: "Remove source"
                                onClicked: builder.update(f => f.sources.splice(srcBox.index, 1))
                            }
                        }
                    }
                }
                Action {
                    text: "Add another source"
                    enabled: builder.form.sources.length < 8
                    onClicked: builder.update(f => f.sources.push({ kinds: [1], who: "follows" }))
                }

                Text { textFormat: Text.PlainText; Layout.topMargin: 6; text: "Show"; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 15 }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Picker {
                        Layout.preferredWidth: 170
                        model: ["Replies too", "No replies", "Only replies"]
                        readonly property var values: ["all", "hide", "only"]
                        currentIndex: Math.max(0, values.indexOf(builder.form.replies || "all"))
                        onActivated: (i) => builder.form.replies = values[i]
                        Accessible.name: "Replies"
                    }
                    Toggle { text: "Only posts with media"; checked: !!builder.form.media_only; onToggled: builder.form.media_only = checked }
                    Toggle { text: "Compact"; checked: !!builder.form.compact; onToggled: builder.form.compact = checked }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Picker {
                        Layout.preferredWidth: 170
                        model: ["Newest first", "Most engagement", "Most trusted"]
                        readonly property var values: ["recent", "top", "trusted"]
                        currentIndex: Math.max(0, values.indexOf(builder.form.sort || "recent"))
                        onActivated: (i) => builder.form.sort = values[i]
                        Accessible.name: "Order"
                    }
                    Label {
                        textFormat: Text.PlainText
                        Layout.fillWidth: true
                        visible: (builder.form.sort || "recent") !== "recent"
                        text: builder.form.sort === "top"
                              ? (builder.byRanking ? "In the ranking's order." : "Reactions, reposts, replies and zaps this computer has seen.")
                              : "People you trust most first, then engagement."
                        color: Skin.textMuted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Toggle {
                        text: "Leave out posts with a content warning"
                        checked: !!builder.form.hide_warned
                        onToggled: builder.form.hide_warned = checked
                    }
                    Toggle {
                        text: "Leave out compromised keys"
                        checked: !!builder.form.hide_compromised
                        onToggled: builder.form.hide_compromised = checked
                        Accessible.description: "Hides posts from keys that people you trust say were compromised or replaced."
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Field {
                        Layout.fillWidth: true
                        placeholderText: "Only these languages (e.g. eng, spa, deu)"
                        text: builder.form.languages || ""
                        onTextEdited: builder.form.languages = text
                        Accessible.description: "Three-letter language codes. Posts too short to tell stay in."
                    }
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "Zapped at least" }
                    Stepper {
                        from: 0; to: 1000000; stepSize: 100
                        value: builder.form.min_zap_sats || 0
                        onValueModified: builder.form.min_zap_sats = value
                        implicitHeight: 28
                        font.pixelSize: 12
                        Accessible.name: "Minimum sats zapped"
                    }
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "sats" }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Field {
                        Layout.fillWidth: true
                        placeholderText: "Hide posts with these words"
                        text: builder.form.exclude || ""
                        onTextEdited: builder.form.exclude = text
                    }
                    Field {
                        Layout.fillWidth: true
                        placeholderText: "Only posts with these words"
                        text: builder.form.include || ""
                        onTextEdited: builder.form.include = text
                    }
                }
                // Semantic filter: checked on this computer by a small model.
                Field {
                    Layout.fillWidth: true
                    placeholderText: "Only posts about… (e.g. “thoughtful posts about running a small business”)"
                    text: builder.form.about || ""
                    onTextEdited: builder.form.about = text
                    Accessible.description: "Keeps posts close in meaning to this description. A small model on this computer checks each post; the first time, it downloads (about 30 MB)."
                }
                RowLayout {
                    visible: (builder.form.about || "").trim().length > 0
                    spacing: 8
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "How closely" }
                    Picker {
                        Layout.preferredWidth: 150
                        model: ["Loosely", "Normal", "Strictly"]
                        readonly property var values: [0.2, 0, 0.4]
                        currentIndex: { const c = builder.form.closeness || 0; return c === 0 ? 1 : c < 0.3 ? 0 : 2 }
                        onActivated: (i) => builder.form.closeness = values[i]
                        Accessible.name: "How closely posts must match"
                    }
                    Label { textFormat: Text.PlainText; Layout.fillWidth: true; text: "Checked on this computer; nothing is sent anywhere."; color: Skin.textMuted; font.pixelSize: 12 }
                }
                // Fuzzy rule: judged by the user's own local LLM, when set up.
                Field {
                    Layout.fillWidth: true
                    placeholderText: Actions.classifierModel.length > 0
                        ? "Rule for your local model (e.g. “no memes”, “only posts with code”)"
                        : "Rule for a local model: set one up in Settings › Lenore first"
                    enabled: Actions.classifierModel.length > 0 || (builder.form.rule || "").length > 0
                    text: builder.form.rule || ""
                    onTextEdited: builder.form.rule = text
                    Accessible.description: "Your local model reads each post and keeps the ones that fit. Posts show until it has judged them."
                }
                RowLayout {
                    spacing: 8
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "Strangers need a trust score of at least" }
                    Stepper {
                        from: 0; to: 100
                        value: builder.form.min_rank || 0
                        onValueModified: builder.form.min_rank = value
                        implicitHeight: 28
                        font.pixelSize: 12
                        Accessible.name: "Minimum trust score for people you don't follow"
                    }
                }
                RowLayout {
                    spacing: 8
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "Proof of work of at least" }
                    Stepper {
                        from: 0; to: 40
                        value: builder.form.min_pow || 0
                        onValueModified: builder.form.min_pow = value
                        implicitHeight: 28
                        font.pixelSize: 12
                        Accessible.name: "Minimum proof of work, bits"
                    }
                    Label { textFormat: Text.PlainText; Layout.fillWidth: false; text: "bits (0 = any)" }
                }

                Text {
                    textFormat: Text.PlainText
                    Layout.fillWidth: true
                    visible: builder.error.length > 0
                    text: builder.error
                    color: Skin.dangerText
                    font.family: Skin.bodyFont
                    font.pixelSize: 13
                    wrapMode: Text.Wrap
                    Accessible.role: Accessible.AlertMessage
                }
            }
        }
        // Always in view, below the form however long it gets.
        Rectangle { visible: builder.tab === 0; Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }
        RowLayout {
            visible: builder.tab === 0
            Layout.fillWidth: true
            Layout.margins: 16
            Item { Layout.fillWidth: true }
            Action { text: "Cancel"; onClicked: builder.close() }
            Action {
                primary: true
                text: builder.editing ? "Save column" : "Add column"
                onClicked: { builder.error = ""; Decks.saveForm(builder.columnId, JSON.stringify(builder.form)) }
            }
        }

        // ---------------------------------------------------------- Import
        ColumnLayout {
            visible: builder.tab === 1
            Layout.fillWidth: true
            Layout.margins: 16
            spacing: 10
            Label { textFormat: Text.PlainText; text: "Paste a shared column (naddr) or a spell (nevent). You get your own copy to change." }
            RowLayout {
                Layout.fillWidth: true
                Field {
                    id: importLink
                    Layout.fillWidth: true
                    mono: true
                    placeholderText: "naddr1… or nevent1…"
                    onAccepted: Decks.previewImport(text)
                }
                Action { text: Decks.busy ? "Looking…" : "Look up"; enabled: !Decks.busy && importLink.text.length > 0
                    onClicked: Decks.previewImport(importLink.text) }
            }
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                visible: !!builder.preview && !builder.preview.ok
                text: builder.preview && builder.preview.error ? builder.preview.error : ""
                color: Skin.dangerText
                font.family: Skin.bodyFont
                font.pixelSize: 13
                wrapMode: Text.Wrap
            }
            Rectangle {
                visible: !!builder.preview && builder.preview.ok
                Layout.fillWidth: true
                implicitHeight: previewCol.implicitHeight + 24
                color: "transparent"
                radius: Skin.radius / 2
                border.width: 1
                border.color: Skin.line
                ColumnLayout {
                    id: previewCol
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
                    spacing: 6
                    Text { Layout.fillWidth: true; text: builder.preview && builder.preview.ok ? builder.preview.title : ""
                        textFormat: Text.PlainText; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 17; elide: Text.ElideRight }
                    Label { text: builder.preview && builder.preview.ok ? "Shared by " + builder.preview.author : ""; textFormat: Text.PlainText; }
                    Label { visible: text.length > 0; text: builder.preview && builder.preview.ok ? builder.preview.description : ""; textFormat: Text.PlainText; color: Skin.text }
                    Repeater {
                        model: builder.preview && builder.preview.ok ? builder.preview.sources : []
                        Text { required property string modelData; Layout.fillWidth: true; text: "• " + modelData; textFormat: Text.PlainText
                            wrapMode: Text.Wrap; color: Skin.textMuted; font.family: Skin.monoFont; font.pixelSize: 11 }
                    }
                    Label {
                        visible: builder.preview && builder.preview.ok && builder.preview.relays.length > 0
                        text: builder.preview && builder.preview.ok ? "Connects you to: " + builder.preview.relays.join(", ") : ""
                        textFormat: Text.PlainText
                        color: Skin.dangerText
                    }
                    Label { textFormat: Text.PlainText; text: "“People I follow” in a shared column means your follows, not the author's." }
                    Toggle { id: keepSync; text: "Keep in sync with the author's changes" }
                }
            }
            Text {
                textFormat: Text.PlainText
                visible: builder.shared.length > 0 && !(builder.preview && builder.preview.ok)
                Layout.topMargin: 6
                text: "Columns from your network"
                color: Skin.text; font.family: Skin.displayFont; font.pixelSize: 15
            }
            ListView {
                visible: builder.shared.length > 0 && !(builder.preview && builder.preview.ok)
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(contentHeight, 260)
                clip: true
                model: builder.shared
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width
                    leftPadding: 8
                    onClicked: { importLink.text = modelData.naddr; Decks.previewImport(modelData.naddr) }
                    background: Rectangle { color: parent.hovered || parent.visualFocus ? Skin.surfaceRaised : "transparent"; radius: Skin.radius / 3 }
                    Accessible.name: modelData.title + " by " + modelData.author_name
                    contentItem: ColumnLayout {
                        spacing: 1
                        Text { Layout.fillWidth: true; text: modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight
                            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14 }
                        Text { Layout.fillWidth: true; text: modelData.author_name + (modelData.summary.length > 0 ? " · " + modelData.summary : "")
                            textFormat: Text.PlainText; elide: Text.ElideRight; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                Item { Layout.fillWidth: true }
                Action { text: "Cancel"; onClicked: builder.close() }
                Action {
                    primary: true
                    text: "Add column"
                    enabled: !!builder.preview && builder.preview.ok
                    onClicked: { Decks.addImported(keepSync.checked); builder.close() }
                }
            }
        }
    }
}
