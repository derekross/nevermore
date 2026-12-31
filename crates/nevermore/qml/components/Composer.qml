import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import QtMultimedia
import app.nevermore

// Write a note, a poll or an event, or reply to a note. Proof of work is
// optional per post. Articles and audio rooms have their own editors: their
// tabs hand what's been typed over to them.
Popup {
    id: composer
    /// Write an article instead; `text` (what was typed) starts its body.
    signal articleRequested(string text)
    /// Start an audio room instead; `text` (what was typed) names it.
    signal roomRequested(string text)
    // Set when replying: { id, author, content }.
    property var replyTo: null
    /// The note being quoted ({id, pubkey, author, text, link}), or null.
    /// Its link is added below the text when posting.
    property var quoting: null
    // People you trust say the person you're replying to has a compromised key.
    property string keyWarning: ""
    onReplyToChanged: { keyWarning = ""; if (replyTo && replyTo.pubkey) Actions.checkKeyWarning(replyTo.pubkey) }
    Connections {
        target: Actions
        function onKeyWarning(keys, warning) { if (composer.replyTo && keys === composer.replyTo.pubkey) composer.keyWarning = warning }
    }
    // -1 = my default, 0 = off, n = custom bits.
    property int pow: -1
    // "note", "poll" or "event" (replies are always notes).
    property string mode: "note"
    // Custom emoji picked into this text: shortcode -> image URL.
    property var customEmoji: ({})
    property bool warn: false

    // Voice note: the finished recording waiting to be posted, and the
    // microphone levels seen while recording (drawn as the waveform).
    property string recordedUrl: ""
    property int recordedMs: 0
    property var levels: []
    property bool autoPostVoice: false
    readonly property string voiceState: voiceRecorder.active ? "recording" : recordedUrl.length > 0 ? "recorded" : "idle"
    function discardVoice() { if (recordedUrl.length > 0) Actions.discardRecording(recordedUrl); recordedUrl = ""; recordedMs = 0; levels = [] }
    function clockOf(ms) { const s = Math.floor(ms / 1000); return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0") }
    /// `n` bars from the level history (averaged, or stretched if short).
    function barsOf(list, n) {
        if (list.length === 0) return Array(n).fill(0)
        const out = []
        for (let i = 0; i < n; i++) {
            const a = Math.floor(i * list.length / n), b = Math.max(a + 1, Math.floor((i + 1) * list.length / n))
            let sum = 0
            for (let j = a; j < b; j++) sum += list[j]
            out.push(sum / (b - a))
        }
        return out
    }
    // Sending carries on with the window closed (the rail shows it); a failed
    // post keeps its draft until you retry or discard it.
    property bool sending: false
    property string failure: ""
    property bool stopped: false
    /// Reopen the post that's sending or failed instead of starting another.
    function resume() { if (sending || failure.length > 0 || Actions.uploading) { open(); return true } return false }
    /// Throw away what's written, and its draft.
    function discardDraft() { dropDraft(); failure = ""; editor.text = ""; mentions.reset(); replyTo = null; quoting = null; reset(); close() }
    onClosed: {
        if (sending) return  // keep the recording: it's being sent
        if (voiceRecorder.active) { voiceRecorder.discard = true; voiceRecorder.item.finish() }
        if (failure.length === 0) discardVoice()
        // Kept as a draft (and one copy on your relays), or dropped if emptied.
        if (failure.length === 0) keepDraft(true)
    }

    // Drafts (NIP-37): saved here as you type, on your relays when closed.
    // Notes only (not polls, events or voice).
    /// This draft's address ("" until there's something to keep).
    property string draftId: ""
    /// What was last saved to relays, so closing unchanged doesn't ask the
    /// signer again.
    property string syncedJson: ""
    readonly property bool hasDraft: mode === "note" && (editor.text.trim().length > 0 || quoting !== null)
    function draftJson() {
        return JSON.stringify({
            d: draftId, text: mentions.expand(editor.text), typed: editor.text, picked: mentions.picked,
            reply_to: replyTo && replyTo.id ? replyTo : null, quoting: quoting,
            warning: warn ? cwReason.text : null })
    }
    /// Save what's written: here only, or (`toRelays`) here and on relays.
    /// Nothing written: the draft goes.
    function keepDraft(toRelays) {
        if (sending) return
        if (!hasDraft) { if (toRelays) dropDraft(); return }
        if (draftId.length === 0) draftId = NoteDrafts.newId()
        const json = draftJson()
        if (toRelays && json !== syncedJson) { syncedJson = json; NoteDrafts.sync(json) }
        else NoteDrafts.save(json)
    }
    function dropDraft() { if (draftId.length > 0) NoteDrafts.remove(draftId); draftId = ""; syncedJson = "" }
    /// Start afresh (the last one was kept or dropped on close).
    function freshDraft() { draftId = ""; syncedJson = ""; editor.text = ""; mentions.reset() }
    /// Open a draft (a NoteDraft object), keeping what's open now.
    function openDraft(d) {
        if (sending) { open(); return }
        if (visible && d.d !== draftId) keepDraft(true)
        failure = ""
        replyTo = d.reply_to || null
        quoting = d.quoting || null
        reset()
        draftId = d.d
        editor.text = d.typed && d.typed.length > 0 ? d.typed : d.text
        mentions.picked = d.typed && d.picked ? d.picked : ({})
        if (d.warning !== null && d.warning !== undefined) { warn = true; cwReason.text = d.warning }
        syncedJson = draftJson()
        open()
        editor.cursorPosition = editor.length
    }
    /// The draft for this reply or quote, if there is one.
    function draftFor(test) { return JSON.parse(NoteDrafts.listJson || "[]").find(test) || null }
    Timer { id: autosave; interval: 1200; onTriggered: composer.keepDraft(false) }
    Connections {
        target: editor
        function onTextChanged() { if (composer.visible && !composer.sending) autosave.restart() }
    }
    Connections {
        target: NoteDrafts
        function onFailed(message) { Actions.notify(message) }
    }
    function reset() { discardVoice(); pow = -1; mode = "note"; customEmoji = ({}); warn = false; cwReason.text = ""
        pollOptions = ["", ""]; pollMultiple = false; pollHours = 24
        eventTitle.text = ""; eventAllDay = false; eventLocation.text = ""
        const t = new Date(Date.now() + 86400000); eventDate.text = isoDate(t); eventTime.text = "19:00"; eventEndDate.text = ""; eventEndTime.text = "" }
    function compose() { if (resume()) return; freshDraft(); replyTo = null; quoting = null; reset(); open() }
    /// A new note with this file and these words, to finish and send.
    function composeWith(file, text) {
        if (resume()) { Actions.notify("Finish this note first, then share the picture again."); return }
        compose()
        editor.text = text
        editor.cursorPosition = editor.length
        Actions.attach(file)
    }
    /// Replying to a note you have a draft for reopens that draft.
    function replyToNote(note) {
        if (resume()) return
        const d = note && note.id ? draftFor(x => x.reply_to && x.reply_to.id === note.id && !x.quoting) : null
        if (d) { openDraft(d); return }
        freshDraft(); replyTo = note; quoting = null; reset(); open()
    }
    /// Quote a note: the composer opens with its link below, to write above it.
    function quoteNote(eventId, authorHex, authorName, text) {
        if (resume()) return
        const link = Nav.quoteLink(eventId, authorHex)
        const d = link.length > 0 ? draftFor(x => x.quoting && x.quoting.id === eventId && !x.reply_to) : null
        if (d) { openDraft(d); return }
        compose()
        if (link.length === 0) return
        quoting = { id: eventId, pubkey: authorHex, author: authorName || "", text: text || "", link: link }
    }

    /// Quote a stream, room or other address: its link goes below, like a note.
    function quoteAddress(naddr, title, authorName) {
        if (resume()) return
        const d = draftFor(x => x.quoting && x.quoting.link === "nostr:" + naddr && !x.reply_to)
        if (d) { openDraft(d); return }
        compose()
        if (!/^naddr1[0-9a-z]+$/.test(naddr || "")) return
        quoting = { id: "", pubkey: "", author: authorName || "", text: title || "", link: "nostr:" + naddr }
    }

    // Poll
    property var pollOptions: ["", ""]
    property bool pollMultiple: false
    property int pollHours: 24
    // Event
    property bool eventAllDay: false
    function isoDate(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    /// "YYYY-MM-DD" + "HH:MM" in this computer's time zone -> unix seconds, or -1.
    function toUnix(date, time) {
        const d = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date.trim()), t = /^(\d{1,2}):(\d{2})$/.exec(time.trim())
        if (!d || !t) return -1
        const v = new Date(+d[1], +d[2] - 1, +d[3], +t[1], +t[2])
        if (isNaN(v.getTime()) || v.getMonth() !== +d[2] - 1 || +t[1] > 23 || +t[2] > 59) return -1
        return Math.floor(v.getTime() / 1000)
    }
    readonly property string eventProblem: {
        if (mode !== "event") return ""
        if (eventTitle.text.trim().length === 0) return "Give the event a title"
        if (!/^\d{4}-\d{2}-\d{2}$/.test(eventDate.text.trim())) return "Start date as YYYY-MM-DD"
        if (!eventAllDay && toUnix(eventDate.text, eventTime.text) < 0) return "Start time as HH:MM"
        if (eventEndDate.text.trim().length > 0) {
            if (!/^\d{4}-\d{2}-\d{2}$/.test(eventEndDate.text.trim())) return "End date as YYYY-MM-DD"
            if (eventAllDay && eventEndDate.text.trim() < eventDate.text.trim()) return "The end is before the start"
            if (!eventAllDay && toUnix(eventEndDate.text, eventEndTime.text || "23:59") <= toUnix(eventDate.text, eventTime.text)) return "The end is before the start"
        }
        return ""
    }
    readonly property int filledOptions: pollOptions.filter(o => o.trim().length > 0).length
    function extrasJson() {
        const emoji = Object.keys(customEmoji).map(c => [c, customEmoji[c]])
        return JSON.stringify({ content_warning: warn ? cwReason.text.trim() : null, emoji: emoji })
    }
    function insertEmoji(text, code, url) {
        if (mode === "event" && eventTitle.activeFocus) { eventTitle.insert(eventTitle.cursorPosition, text); return }
        editor.insert(editor.cursorPosition, text)
        if (code.length > 0) { const m = customEmoji; m[code] = url; customEmoji = m }
        editor.forceActiveFocus()
    }
    function pickGif() { gifPicker.open() }

    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.12)
    width: Math.min(680, parent.width - 48)
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    onOpened: editor.forceActiveFocus()
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }

    Connections {
        target: Actions
        function onFinished(ok) {
            if (!composer.sending) return
            composer.sending = false
            if (ok) { composer.dropDraft(); composer.failure = ""; editor.text = ""; mentions.reset(); composer.replyTo = null; composer.quoting = null; composer.reset(); composer.close() }
            // Stopped while watching: back to the draft, nothing failed.
            else if (composer.stopped) composer.failure = ""
            else composer.failure = Actions.notice.length > 0 ? Actions.notice : "Couldn't post."
            composer.stopped = false
        }
    }

    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    readonly property int effectiveBits: pow < 0 ? Actions.powBits : pow

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 18
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            spacing: 6
            Repeater {
                model: composer.replyTo
                    ? [{ key: "note", label: "Text" }, { key: "voice", label: "Voice" }]
                    : [{ key: "note", label: "Note" }, { key: "poll", label: "Poll" }, { key: "event", label: "Event" }, { key: "voice", label: "Voice" },
                       { key: "article", label: "Article", tip: "Write a long-form article in the article editor" },
                       { key: "room", label: "Room", tip: "Start a live audio room" }]
                Chip {
                    required property var modelData
                    text: modelData.label
                    checked: composer.mode === modelData.key
                    enabled: !composer.sending && composer.voiceState !== "recording"
                    ToolTip.visible: hovered && !!modelData.tip
                    ToolTip.delay: 500
                    ToolTip.text: modelData.tip || ""
                    onClicked: {
                        if (modelData.key === "article" || modelData.key === "room") {
                            // Hand over to its own editor, taking what was typed along.
                            const text = mentions.expand(editor.text).trim()
                            const article = modelData.key === "article"
                            checked = false
                            editor.text = ""; mentions.reset(); composer.close()
                            if (article) composer.articleRequested(text)
                            else composer.roomRequested(text.split("\n")[0].slice(0, 120))
                            return
                        }
                        composer.mode = modelData.key
                        if (modelData.key === "event") eventTitle.forceActiveFocus()
                        else if (modelData.key !== "voice") editor.forceActiveFocus()
                    }
                    Accessible.name: composer.replyTo ? "Reply with " + modelData.label.toLowerCase()
                        : modelData.key === "article" ? "Write an article" : modelData.key === "room" ? "Start an audio room" : "Write a " + modelData.label.toLowerCase()
                }
            }
            Item { Layout.fillWidth: true }
            // Your other drafts.
            Chip {
                id: draftsChip
                readonly property int others: NoteDrafts.count - (composer.draftId.length > 0 && NoteDrafts.listJson.indexOf('"d":"' + composer.draftId + '"') >= 0 ? 1 : 0)
                visible: !composer.sending && (others > 0 || draftsPop.opened)
                text: "Drafts · " + others
                checked: draftsPop.opened
                onClicked: { if (draftsPop.opened) draftsPop.close(); else { NoteDrafts.fetchRemote(); draftsPop.open() } }
                Accessible.name: others + " other drafts"
                Popup {
                    id: draftsPop
                    y: draftsChip.height + 6
                    x: draftsChip.width - width
                    width: 380
                    height: Math.min(420, draftsView.contentHeight + 2)
                    padding: 1
                    background: Rectangle { color: Skin.surfaceRaised; radius: Skin.radius / 2; border.width: 1; border.color: Skin.lineActive }
                    DraftList {
                        id: draftsView
                        anchors.fill: parent
                        except: composer.draftId
                        onPicked: (d) => { draftsPop.close(); composer.openDraft(d) }
                    }
                }
            }
        }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: composer.replyTo !== null
            text: composer.replyTo ? "Reply to " + composer.replyTo.author : "New note"
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize - 4
            font.weight: Skin.titleWeight
            elide: Text.ElideRight
            Accessible.role: Accessible.Heading
        }

        Text {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: composer.replyTo !== null
            text: composer.replyTo ? composer.replyTo.content : ""
            textFormat: Text.PlainText
            maximumLineCount: 3
            elide: Text.ElideRight
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Text {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            visible: composer.replyTo !== null && composer.keyWarning.length > 0
            text: "⚠ " + composer.keyWarning
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.dangerText
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 2
        }

        TextField {
            id: eventTitle
            visible: composer.mode === "event"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            placeholderText: "Event title"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize + 2
            maximumLength: 200
            background: Rectangle { implicitHeight: 40; color: Skin.inset; radius: Skin.radius / 3
                border.width: eventTitle.activeFocus ? 2 : 1; border.color: eventTitle.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Event title"
        }
        ScrollView {
            visible: composer.mode !== "voice"
            Layout.fillWidth: true
            Layout.preferredHeight: composer.mode === "note" ? 160 : 90
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            TextArea {
                id: editor
                cursorDelegate: Caret { textArea: editor }
                enabled: !composer.sending
                wrapMode: TextEdit.Wrap
                placeholderText: composer.replyTo ? "Write your reply"
                    : composer.mode === "poll" ? "Ask a question"
                    : composer.mode === "event" ? "What's it about? (optional)" : "What's on your mind?"
                placeholderTextColor: Skin.textMuted
                color: Skin.text
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize + 1
                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                    border.width: editor.activeFocus ? 2 : 1; border.color: editor.activeFocus ? Skin.link : Skin.line }
                Accessible.name: composer.replyTo ? "Reply" : composer.mode === "poll" ? "Poll question" : composer.mode === "event" ? "Event description" : "Note"
                Keys.onShortcutOverride: (e) => mentions.override(e)
                Keys.onPressed: (e) => {
                    if (mentions.key(e)) return
                    // A copied picture (or picture files) attaches and starts
                    // uploading; anything else pastes as text.
                    if (e.matches(StandardKey.Paste) && composer.mode === "note" && !composer.sending && Actions.pasteMedia()) {
                        e.accepted = true; return
                    }
                    if ((e.modifiers & Qt.ControlModifier) && (e.key === Qt.Key_Return || e.key === Qt.Key_Enter)) {
                        composer.send(); e.accepted = true
                    }
                }
                MentionPopup { id: mentions; editor: editor }
                SpellCheck {
                    id: spell
                    editor: editor
                    pasteWith: () => { if (!(composer.mode === "note" && !composer.sending && Actions.pasteMedia())) editor.paste() }
                }
                ContextMenu.menu: spell.menu
                ContextMenu.onRequested: (p) => spell.prepare(p)
            }
        }

        // The quoted note, as it will appear under the post.
        RowLayout {
            visible: composer.quoting !== null && composer.mode === "note"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            spacing: 8
            QuoteCard {
                Layout.fillWidth: true
                note: composer.quoting || ({})
                enabled: false
            }
            IconButton {
                Layout.alignment: Qt.AlignTop
                iconPath: Icons.close
                label: "Remove the quote"
                onClicked: composer.quoting = null
            }
        }

        // Poll: options, single or multiple choice, how long it's open.
        ColumnLayout {
            visible: composer.mode === "poll"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            spacing: 6
            Repeater {
                model: composer.pollOptions.length
                RowLayout {
                    required property int index
                    Layout.fillWidth: true
                    spacing: 6
                    TextField {
                        id: optionField
                        Layout.fillWidth: true
                        text: composer.pollOptions[index] || ""
                        placeholderText: "Option " + (index + 1)
                        placeholderTextColor: Skin.textMuted
                        color: Skin.text; font.family: Skin.bodyFont
                        maximumLength: 200
                        onTextEdited: { const o = composer.pollOptions.slice(); o[index] = text; composer.pollOptions = o }
                        Keys.onReturnPressed: if (index === composer.pollOptions.length - 1 && composer.pollOptions.length < 12) composer.pollOptions = composer.pollOptions.concat([""])
                        background: Rectangle { implicitHeight: 34; color: Skin.inset; radius: Skin.radius / 3
                            border.width: optionField.activeFocus ? 2 : 1; border.color: optionField.activeFocus ? Skin.link : Skin.line }
                        Accessible.name: "Poll option " + (index + 1)
                    }
                    IconButton {
                        visible: composer.pollOptions.length > 2
                        iconPath: Icons.close
                        label: "Remove option " + (index + 1)
                        onClicked: { const o = composer.pollOptions.slice(); o.splice(index, 1); composer.pollOptions = o }
                    }
                }
            }
            RowLayout {
                spacing: 8
                Chip { text: "+ Add option"; checkable: false; enabled: composer.pollOptions.length < 12
                    onClicked: composer.pollOptions = composer.pollOptions.concat([""]) }
                Item { Layout.fillWidth: true }
                Toggle { text: "People can pick more than one"; checked: composer.pollMultiple; onToggled: composer.pollMultiple = checked }
            }
            RowLayout {
                spacing: 6
                Text { textFormat: Text.PlainText; text: "Closes in"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                Repeater {
                    model: [{ h: 24, l: "1 day" }, { h: 72, l: "3 days" }, { h: 168, l: "1 week" }, { h: 0, l: "Never" }]
                    Chip { required property var modelData; text: modelData.l; checked: composer.pollHours === modelData.h
                        onClicked: composer.pollHours = modelData.h; Accessible.name: "Poll closes in " + modelData.l }
                }
            }
        }

        // Event (NIP-52): when and where.
        GridLayout {
            visible: composer.mode === "event"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            columns: 3
            columnSpacing: 8
            rowSpacing: 6
            component SmallField: TextField {
                id: sf
                placeholderTextColor: Skin.textMuted
                color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                background: Rectangle { implicitHeight: 32; color: Skin.inset; radius: Skin.radius / 3
                    border.width: sf.activeFocus ? 2 : 1; border.color: sf.activeFocus ? Skin.link : Skin.line }
            }
            Text { textFormat: Text.PlainText; text: "Starts"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            SmallField { id: eventDate; Layout.preferredWidth: 130; placeholderText: "YYYY-MM-DD"; inputMask: "9999-99-99;_"; Accessible.name: "Start date" }
            SmallField { id: eventTime; Layout.preferredWidth: 80; visible: !composer.eventAllDay; placeholderText: "HH:MM"; Accessible.name: "Start time" }
            Text { textFormat: Text.PlainText; text: "Ends"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            SmallField { id: eventEndDate; Layout.preferredWidth: 130; placeholderText: "Optional"; Accessible.name: "End date (optional)" }
            SmallField { id: eventEndTime; Layout.preferredWidth: 80; visible: !composer.eventAllDay; placeholderText: "HH:MM"; Accessible.name: "End time (optional)" }
            Item { width: 1 }
            Toggle { Layout.columnSpan: 2; text: "All day"; checked: composer.eventAllDay; onToggled: composer.eventAllDay = checked }
            Text { textFormat: Text.PlainText; text: "Where"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            SmallField { id: eventLocation; Layout.columnSpan: 2; Layout.preferredWidth: 360; placeholderText: "Place or link (optional)"; maximumLength: 300; Accessible.name: "Location" }
            Text {
                Layout.columnSpan: 3
                textFormat: Text.PlainText
                readonly property string tz: Actions.localTimeZone()
                text: composer.eventProblem.length > 0 ? composer.eventProblem
                    : composer.eventAllDay ? "An all-day event" : "Times are in " + (tz.length > 0 ? tz : "your time zone")
                color: composer.eventProblem.length > 0 ? Skin.dangerText : Skin.textMuted
                font.family: Skin.bodyFont; font.pixelSize: 12
            }
        }

        // Attachments: uploaded to your Blossom servers (metadata removed).
        Flow {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: composer.mode === "note" ? JSON.parse(Actions.attachmentsJson || "[]") : []
                Rectangle {
                    required property var modelData
                    required property int index
                    width: 96; height: 96
                    radius: Skin.radius / 3
                    color: Skin.inset
                    border.width: 1; border.color: Skin.line
                    clip: true
                    AnimatedImage { anchors.fill: parent; anchors.margins: 1; visible: modelData.mime.startsWith("image/")
                        source: visible ? modelData.url : ""; fillMode: Image.PreserveAspectCrop; asynchronous: true; sourceSize.width: 200 }
                    Text {
                        textFormat: Text.PlainText; anchors.centerIn: parent; visible: !modelData.mime.startsWith("image/"); text: modelData.mime.split("/")[0]
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
                    // Click a picture to see it large.
                    MouseArea {
                        anchors.fill: parent
                        enabled: modelData.mime.startsWith("image/")
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: attachmentViewer.show(modelData.url, "Attachment " + (index + 1))
                    }
                    IconButton { anchors.top: parent.top; anchors.right: parent.right; iconPath: Icons.close; label: "Remove attachment"
                        onClicked: Actions.removeAttachment(index) }
                }
            }
            // The file uploading now: a ring that fills, its name and stage.
            Rectangle {
                visible: Actions.uploading && composer.mode === "note"
                width: 96; height: 96
                radius: Skin.radius / 3
                color: Skin.inset
                border.width: 1; border.color: Skin.lineActive
                Accessible.name: "Uploading " + Actions.uploadName + ". " + Actions.uploadStatus
                ProgressRing {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 14
                    width: 40; height: 40
                    fraction: Actions.uploadFraction
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 26
                    visible: Actions.uploadFraction >= 0
                    textFormat: Text.PlainText
                    text: Math.round(Actions.uploadFraction * 100) + "%"
                    color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 11
                }
                Text {
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
                    textFormat: Text.PlainText
                    text: Actions.uploadName
                    elide: Text.ElideMiddle
                    horizontalAlignment: Text.AlignHCenter
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 11
                }
            }
        }

        // Tools: one quiet row of icons, each with a tooltip.
        RowLayout {
            visible: composer.mode !== "voice"
            Layout.leftMargin: 14
            Layout.rightMargin: 20
            spacing: 2
            component Tool: AbstractButton {
                id: tool
                property string iconPath: ""
                property string glyph: ""
                property string tip: ""
                property bool on: false
                property bool alarm: false
                implicitWidth: 36; implicitHeight: 36
                hoverEnabled: true
                focusPolicy: Qt.TabFocus
                Accessible.name: tip
                Accessible.checkable: checkable
                Accessible.checked: on
                ToolTip.visible: hovered && tip.length > 0
                ToolTip.text: tip
                ToolTip.delay: 300
                opacity: enabled ? 1 : 0.4
                background: Rectangle {
                    radius: Skin.pill > 0 ? width / 2 : Skin.radius / 3
                    color: tool.alarm ? Qt.alpha(Skin.danger, 0.18) : tool.on ? Qt.alpha(Skin.accent, 0.22)
                         : tool.hovered ? Skin.inset : "transparent"
                    border.width: tool.visualFocus ? 2 : 0
                    border.color: Skin.link
                }
                contentItem: Item {
                    readonly property color tint: tool.alarm ? Skin.dangerText : tool.on ? Skin.accent : tool.hovered ? Skin.text : Skin.textMuted
                    Icon { anchors.centerIn: parent; visible: tool.iconPath.length > 0; path: tool.iconPath; color: parent.tint; size: 20 }
                    Text { anchors.centerIn: parent; visible: tool.glyph.length > 0; text: tool.glyph; textFormat: Text.PlainText
                        color: parent.tint; font.family: Skin.bodyFont; font.pixelSize: 11; font.weight: Font.Bold }
                }
            }
            Tool {
                visible: composer.mode === "note"
                enabled: !Actions.uploading && !composer.sending
                iconPath: Icons.photo
                tip: Actions.uploading ? "Uploading" + (Actions.uploadStatus.length > 0 ? " " + Actions.uploadStatus : "") + "…" : "Add photos or videos"
                onClicked: fileDialog.open()
            }
            Tool {
                visible: composer.mode === "note"
                enabled: !composer.sending
                glyph: "GIF"
                tip: "Add a GIF"
                onClicked: gifPicker.open()
            }
            Tool {
                id: emojiButton
                enabled: !composer.sending
                iconPath: Icons.smile
                tip: "Add an emoji"
                on: emojiPicker.opened
                onClicked: emojiPicker.open()
                EmojiPicker {
                    id: emojiPicker
                    anchorItem: emojiButton
                    onPicked: (text, code, url) => composer.insertEmoji(text, code, url)
                }
            }
            Tool {
                visible: composer.mode === "note"
                enabled: !composer.sending
                iconPath: Icons.warning
                on: composer.warn
                checkable: true
                tip: composer.warn ? "Remove the content warning" : "Add a content warning"
                onClicked: { composer.warn = !composer.warn; if (composer.warn) cwReason.forceActiveFocus() }
            }
            Tool {
                visible: composer.mode === "note"
                enabled: !composer.sending
                iconPath: Icons.pickaxe
                on: composer.effectiveBits > 0
                checkable: true
                tip: composer.effectiveBits > 0 ? "Proof of work is on (" + composer.effectiveBits + " bits)" : "Add proof of work"
                onClicked: composer.pow = composer.effectiveBits > 0 ? 0 : (Actions.powBits > 0 ? Actions.powBits : 16)
            }
            // How much work, shown only when it's on.
            RowLayout {
                visible: composer.effectiveBits > 0 && composer.mode === "note"
                Layout.leftMargin: 8
                spacing: 6
                Stepper {
                    from: 1; to: 32
                    value: Math.max(1, composer.effectiveBits)
                    onValueModified: composer.pow = value
                    implicitHeight: 26
                    font.pixelSize: 12
                    Accessible.name: "Proof of work bits"
                }
                Text {
                    textFormat: Text.PlainText
                    // Reads hashRate so it updates when the speed measurement finishes.
                    text: "bits · " + (Actions.hashRate >= 0 ? Actions.powEstimate(composer.effectiveBits) : "")
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                }
            }
        }
        TextField {
            id: cwReason
            visible: composer.warn && composer.mode === "note"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            placeholderText: "Warning readers see first, e.g. spoilers"
            placeholderTextColor: Skin.textMuted
            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            maximumLength: 200
            background: Rectangle { implicitHeight: 32; color: Skin.inset; radius: Skin.radius / 3
                border.width: cwReason.activeFocus ? 2 : 1; border.color: cwReason.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Content warning"
        }
        // Voice note (NIP-A0 voice message): record, listen back, then post.
        Rectangle {
            id: voicePanel
            visible: composer.mode === "voice"
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            implicitHeight: 168
            radius: Skin.radius / 2
            color: Skin.inset
            border.width: 1
            border.color: composer.voiceState === "recording" ? Qt.alpha(Skin.danger, 0.6) : Skin.line
            readonly property bool recording: composer.voiceState === "recording"
            readonly property bool recorded: composer.voiceState === "recorded"
            readonly property real played: preview.duration > 0 ? preview.position / preview.duration : 0
            // While recording: the newest levels scroll in from the right.
            // Afterwards: the whole recording, with what's been played lit.
            readonly property var bars: recording
                ? Array(Math.max(0, 44 - composer.levels.length)).fill(0).concat(composer.levels.slice(-44))
                : composer.barsOf(composer.levels, 44)

            MediaPlayer {
                id: preview
                source: voicePanel.recorded ? composer.recordedUrl : ""
                audioOutput: AudioOutput {}
            }

            RowLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 20

                // The big button: record, stop, or play back.
                Item {
                    Layout.preferredWidth: 84
                    Layout.preferredHeight: 84
                    // A halo that swells with your voice.
                    Rectangle {
                        anchors.centerIn: parent
                        visible: voicePanel.recording
                        width: 64; height: 64; radius: 32
                        color: Qt.alpha(Skin.danger, 0.25)
                        scale: 1 + Actions.voiceLevel * 0.35 + breathe.value
                        Behavior on scale { NumberAnimation { duration: 90 } }
                        QtObject {
                            id: breathe
                            property real value: 0
                            property var anim: SequentialAnimation {
                                running: voicePanel.recording; loops: Animation.Infinite
                                NumberAnimation { target: breathe; property: "value"; from: 0; to: 0.08; duration: 900; easing.type: Easing.InOutSine }
                                NumberAnimation { target: breathe; property: "value"; from: 0.08; to: 0; duration: 900; easing.type: Easing.InOutSine }
                            }
                        }
                    }
                    AbstractButton {
                        id: bigButton
                        anchors.centerIn: parent
                        width: 64; height: 64
                        enabled: !composer.sending && !Actions.uploading
                        hoverEnabled: true
                        focusPolicy: Qt.TabFocus
                        readonly property string tip: voicePanel.recording ? "Stop recording"
                            : voicePanel.recorded ? (preview.playbackState === MediaPlayer.PlayingState ? "Pause" : "Listen back")
                            : "Start recording"
                        Accessible.name: tip
                        ToolTip.visible: hovered
                        ToolTip.text: tip
                        ToolTip.delay: 300
                        onClicked: {
                            if (voicePanel.recording) voiceRecorder.item.finish()
                            else if (voicePanel.recorded) preview.playbackState === MediaPlayer.PlayingState ? preview.pause() : preview.play()
                            else voiceRecorder.active = true
                        }
                        background: Rectangle {
                            radius: width / 2
                            color: voicePanel.recording ? Skin.danger : voicePanel.recorded ? "transparent" : Skin.accent
                            border.width: voicePanel.recorded ? 2 : (bigButton.visualFocus ? 3 : 0)
                            border.color: bigButton.visualFocus ? Skin.link : Skin.accent
                            scale: bigButton.pressed ? 0.94 : bigButton.hovered ? 1.04 : 1
                            Behavior on scale { NumberAnimation { duration: 120 } }
                        }
                        contentItem: Item {
                            Icon {
                                anchors.centerIn: parent
                                size: 28
                                strokeWidth: 2
                                path: voicePanel.recording ? Icons.stop
                                    : voicePanel.recorded ? (preview.playbackState === MediaPlayer.PlayingState ? Icons.pause : Icons.play)
                                    : Icons.mic
                                color: voicePanel.recorded ? Skin.accent : Skin.onAccent
                            }
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    // Waveform.
                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 56
                        Row {
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Math.max(2, (parent.width - 44 * 4) / 43)
                            Repeater {
                                model: voicePanel.bars
                                Rectangle {
                                    required property var modelData
                                    required property int index
                                    width: 4
                                    height: 4 + modelData * 50
                                    radius: 2
                                    anchors.verticalCenter: parent.verticalCenter
                                    color: voicePanel.recording ? Skin.danger
                                        : voicePanel.recorded && index / 44 < voicePanel.played ? Skin.accent
                                        : voicePanel.recorded ? Skin.textMuted : Qt.alpha(Skin.textMuted, 0.35)
                                    Behavior on height { NumberAnimation { duration: 80 } }
                                }
                            }
                        }
                        // Click the waveform to jump there.
                        MouseArea {
                            anchors.fill: parent
                            enabled: voicePanel.recorded && preview.duration > 0
                            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: (m) => { preview.position = preview.duration * m.x / width; if (preview.playbackState !== MediaPlayer.PlayingState) preview.play() }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Rectangle {
                            visible: voicePanel.recording
                            width: 8; height: 8; radius: 4; color: Skin.danger
                            SequentialAnimation on opacity { running: voicePanel.recording; loops: Animation.Infinite
                                NumberAnimation { to: 0.2; duration: 600 } NumberAnimation { to: 1; duration: 600 } }
                        }
                        Text {
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            text: voicePanel.recording ? "Recording · " + voiceRecorder.clock + " of 1:00"
                                : voicePanel.recorded ? (preview.playbackState === MediaPlayer.PlayingState ? composer.clockOf(preview.position) + " / " : "") + composer.clockOf(composer.recordedMs)
                                : "Press the microphone to record, up to a minute"
                            color: voicePanel.recording ? Skin.dangerText : Skin.textMuted
                            font.family: Skin.bodyFont; font.pixelSize: 13
                            font.features: { "tnum": 1 }
                        }
                        Chip {
                            visible: voicePanel.recorded
                            checkable: false
                            text: "Record again"
                            enabled: !composer.sending
                            onClicked: { preview.stop(); composer.discardVoice(); voiceRecorder.active = true }
                            Accessible.name: "Discard this recording and record again"
                        }
                    }
                }
            }
        }

        // The microphone is open only while recording; a minute at most.
        Loader {
            id: voiceRecorder
            active: false
            property string clock: "0:00"
            property bool discard: false
            sourceComponent: Item {
                function finish() { rec.stop() }
                CaptureSession {
                    audioInput: AudioInput {}
                    recorder: MediaRecorder {
                        id: rec
                        outputLocation: Actions.voiceRecordingUrl()
                        mediaFormat { fileFormat: MediaFormat.Mpeg4Audio; audioCodec: MediaFormat.AudioCodec.AAC }
                        onDurationChanged: {
                            const s = Math.floor(duration / 1000)
                            voiceRecorder.clock = Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0")
                            if (duration >= 60000) stop()
                        }
                        onRecorderStateChanged: {
                            if (recorderState === MediaRecorder.StoppedState && actualLocation.toString().length > 0) {
                                if (voiceRecorder.discard) Actions.discardRecording(actualLocation.toString())
                                else { composer.recordedUrl = actualLocation.toString(); composer.recordedMs = duration }
                                voiceRecorder.active = false
                                if (composer.autoPostVoice) { composer.autoPostVoice = false; composer.send() }
                            }
                        }
                        onErrorOccurred: (error, msg) => { Actions.notify("Couldn't record: " + msg); voiceRecorder.active = false }
                    }
                }
                Component.onCompleted: rec.record()
            }
            onActiveChanged: {
                if (active) { clock = "0:00"; discard = false; composer.levels = []; Actions.startVoiceLevel() }
                else Actions.stopVoiceLevel()
            }
            Connections {
                target: Actions
                enabled: voiceRecorder.active
                function onVoiceLevelChanged() { composer.levels = composer.levels.concat([Actions.voiceLevel]).slice(-1200) }
            }
        }
        GifPicker { id: gifPicker }
        ImageViewer { id: attachmentViewer }
        FileDialog {
            id: fileDialog
            title: "Add photos or videos"
            nameFilters: ["Photos and videos (*.jpg *.jpeg *.png *.gif *.webp *.avif *.mp4 *.webm *.mov)", "All files (*)"]
            fileMode: FileDialog.OpenFiles
            onAccepted: Actions.attach(JSON.stringify(selectedFiles.map(f => f.toString())))
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: Skin.line }

        RowLayout {
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.bottomMargin: 16
            spacing: 10
            Text {
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: composer.failure.length > 0 ? composer.failure
                    : composer.sending ? Actions.progress + "  Esc keeps it going in the background."
                    : Actions.uploading ? Actions.uploadStatus + (Actions.uploadName.length > 0 ? ": " + Actions.uploadName : "")
                    : Actions.busy ? "Post waits for your last action: " + Actions.progress : "Your signer will ask you to approve.  Ctrl+Enter to post."
                color: composer.failure.length > 0 ? Skin.dangerText : Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 13
                elide: Text.ElideRight
            }
            // Throw the draft away (Close keeps it).
            Button {
                id: discardButton
                visible: !voiceRecorder.active && !composer.sending && composer.failure.length === 0 && (composer.hasDraft || composer.draftId.length > 0)
                text: "Discard"
                onClicked: composer.discardDraft()
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: "Throw this away. Close keeps it as a draft."
                contentItem: Text {
                    textFormat: Text.PlainText; text: discardButton.text; color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0; color: "transparent"
                    border.width: discardButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
            Button {
                id: cancelButton
                text: voiceRecorder.active ? "Discard" : composer.sending ? "Stop" : composer.failure.length > 0 ? "Discard" : composer.hasDraft ? "Close" : "Cancel"
                onClicked: {
                    if (voiceRecorder.active) { voiceRecorder.discard = true; voiceRecorder.item.finish(); return }
                    if (composer.sending) { composer.stopped = true; Actions.cancel() }
                    else if (composer.failure.length > 0) composer.discardDraft()
                    else composer.close()
                }
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancelButton.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0; color: "transparent"
                    border.width: cancelButton.visualFocus ? 2 : 1; border.color: cancelButton.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: sendButton
                enabled: !Actions.busy && !Actions.uploading && (
                    composer.mode === "voice" ? composer.voiceState === "recorded"
                    : composer.mode === "poll" ? editor.text.trim().length > 0 && composer.filledOptions >= 2
                    : composer.mode === "event" ? composer.eventProblem.length === 0
                    : (editor.text.trim().length > 0 || composer.quoting !== null || (Actions.attachmentsJson !== "[]" && Actions.attachmentsJson !== "")))
                text: Actions.uploading && composer.mode === "note" ? "Uploading…"
                    : composer.mode === "voice" ? (composer.replyTo ? "Send voice reply" : "Post voice note")
                    : composer.replyTo ? "Reply" : composer.mode === "poll" ? "Post poll" : composer.mode === "event" ? "Post event"
                    : composer.quoting ? "Post quote" : "Post"
                onClicked: composer.send()
                ToolTip.visible: hovered && Actions.busy && !composer.sending
                ToolTip.text: "Waiting for the last action to finish"
                contentItem: Text {
                    textFormat: Text.PlainText; text: sendButton.text; color: sendButton.enabled ? Skin.onAccent : Skin.textMuted
                    font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 100; implicitHeight: 40; radius: Skin.pill > 0 ? 20 : 0
                    color: sendButton.enabled ? Skin.accent : Skin.surfaceRaised
                    border.width: sendButton.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }

    // Test hook: send `text` with `bits` of proof of work.
    // Test hook: type `text` (e.g. "gm @ma") to see suggestions.
    // Test mode: "poll", "event", "emoji", "cw", or "post-poll"/"post-event"
    // (fill in a sample and post it).
    // Test hook (--open=emoji): the emoji picker, for screenshots.
    function testEmoji() { emojiPicker.open() }
    function testDrafts() { draftsShow.start() }
    Timer { id: draftsShow; interval: 7500; onTriggered: draftsPop.open() }
    function testMode(m) {
        if (m === "emoji") { emojiPicker.open(); return }
        if (m === "voice") { mode = "voice"; return }
        if (m === "voice-recorded") {
            // A sample "recording" so the preview can be seen without a microphone.
            mode = "voice"; recordedMs = 23000
            const l = []; for (let i = 0; i < 230; i++) l.push(Math.max(0, Math.min(1, 0.35 + 0.35 * Math.sin(i / 5) * Math.sin(i / 23) + (i % 7) / 30)))
            levels = l; recordedUrl = "file:///nonexistent-sample.m4a"; return
        }
        if (m === "cw") { warn = true; cwReason.text = "Spoilers for the finale"; editor.text = "The raven was the narrator all along."; return }
        mode = m.replace("post-", "")
        if (mode === "poll") { editor.text = "Best time for the next Nostr meetup?"; pollOptions = ["Friday evening", "Saturday morning", "Sunday brunch"] }
        if (mode === "event") { eventTitle.text = "Nostr meetup"; editor.text = "Bring a laptop and your npub."; eventLocation.text = "The Raven Cafe" }
        if (m.startsWith("post-")) send()
    }
    function testType(text) { typeLater.text = text; typeLater.start() }
    Timer { id: typeLater; property string text; interval: 6000
        onTriggered: { editor.forceActiveFocus(); editor.insert(editor.cursorPosition, text) } }
    function testMentionPost(rest) { mentionPost.rest = rest; mentionPost.start() }
    Timer { id: mentionPost; property string rest; interval: 10000
        onTriggered: { mentions.accept(0); editor.insert(editor.cursorPosition, rest); composer.send() } }
    function testSend(text, bits) { editor.text = text; pow = bits; send() }
    // Test hook (--voice, ephemeral only): record for `ms`, then post.
    function testVoice(ms) { mode = "voice"; autoPostVoice = true; voiceRecorder.active = true; voiceStop.interval = ms; voiceStop.start() }
    Timer { id: voiceStop; onTriggered: if (voiceRecorder.item) voiceRecorder.item.finish() }
    function send() {
        if (!sendButton.enabled) return
        failure = ""; stopped = false
        sendNow()
        // Started: carry on in the background, shown on the rail.
        if (Actions.busy) { sending = true; close() }
    }
    function sendNow() {
        if (mode === "voice") {
            Actions.postVoice(recordedUrl, recordedMs, replyTo ? replyTo.id : "")
            // The upload takes the file (and removes it when done).
            recordedUrl = ""
            return
        }
        let text = mentions.expand(editor.text)
        if (quoting && mode === "note") text = (text.trim().length > 0 ? text.replace(/\s+$/, "") + "\n\n" : "") + quoting.link
        if (replyTo) { Actions.reply(replyTo.id, text, pow, extrasJson()); return }
        if (mode === "poll") {
            Actions.postPoll(JSON.stringify({ question: text, options: pollOptions, multiple: pollMultiple,
                hours: pollHours > 0 ? pollHours : null, extras: JSON.parse(extrasJson()) }))
        } else if (mode === "event") {
            const end = eventEndDate.text.trim()
            Actions.postEvent(JSON.stringify({
                title: eventTitle.text, description: text, all_day: eventAllDay, location: eventLocation.text,
                start: eventAllDay ? eventDate.text.trim() : String(toUnix(eventDate.text, eventTime.text)),
                end: end.length === 0 ? "" : eventAllDay ? end : String(toUnix(end, eventEndTime.text || "23:59")),
                tz: eventAllDay ? "" : Actions.localTimeZone() }))
        } else Actions.post(text, pow, extrasJson())
    }
}
