import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// First run for an account: "What do you want to see?" Pick starting points
// (hashtags your follows use, pictures, the best of the week) and/or say it
// in your own words for the assistant. Skipping keeps the starter deck.
Popup {
    id: welcome
    /// Called with a free-text request (the assistant builds it).
    property var ask: null
    readonly property var tags: { try { return JSON.parse(Decks.welcomeTags || "[]") } catch (e) { return [] } }
    readonly property bool canAsk: Decks.assistant.length > 0

    // Starting points as builder forms (see nm_core::colform::ColumnForm).
    function hashtagForm(t) {
        return { title: "#" + t, description: "Posts tagged #" + t,
                 sources: [{ kinds: [1], who: "follows", hashtags: t }, { kinds: [1], who: "everyone", hashtags: t, since: "7d" }],
                 replies: "hide", min_rank: 5 }
    }
    readonly property var fixed: [
        { label: "Pictures from people I follow", form: { title: "Pictures", description: "Pictures from people you follow", sources: [{ kinds: [20, 1], who: "follows" }], media_only: true, replies: "hide" } },
        { label: "Videos", form: { title: "Videos", description: "Videos from people you follow", sources: [{ kinds: [21, 22, 34235, 34236], who: "follows" }] } },
        { label: "Best of my network this week", form: { title: "Best this week", description: "Most engagement among people you follow", sources: [{ kinds: [1], who: "follows", since: "7d" }], replies: "hide", sort: "top" } }
    ]
    property var picked: ({})
    readonly property int pickedCount: Object.keys(picked).filter(k => picked[k]).length

    function toggle(key, on) { const p = Object.assign({}, picked); p[key] = on; picked = p }
    function finish() {
        for (const t of tags) if (picked["#" + t]) Decks.saveForm("", JSON.stringify(hashtagForm(t)))
        for (const f of fixed) if (picked[f.label]) Decks.saveForm("", JSON.stringify(f.form))
        const q = request.text.trim()
        Decks.dismissWelcome()
        close()
        if (q.length > 0) {
            if (canAsk && ask) ask(q)
            else Decks.addBuiltin("search:" + q, q, "Search")
        }
    }

    // Test runs (--ephemeral) always look like a first run: only with --welcome=1.
    readonly property var win: parent ? parent.Window.window : null
    visible: Decks.welcome && Session.state === "signedIn" && !!win && (!win.testMode || win.arg("welcome") === "1")
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(620, parent.width - 48)
    modal: true
    focus: true
    padding: 28
    closePolicy: Popup.NoAutoClose
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.6) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }
    onOpened: request.forceActiveFocus()

    contentItem: ColumnLayout {
        spacing: 14
        RavenMark { Layout.alignment: Qt.AlignHCenter; size: 44; tiled: true }
        Text {
            Layout.fillWidth: true
            text: "What do you want to see?"
            textFormat: Text.PlainText
            horizontalAlignment: Text.AlignHCenter
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize
            font.weight: Skin.titleWeight
            Accessible.role: Accessible.Heading
        }
        Text {
            Layout.fillWidth: true
            text: welcome.canAsk
                  ? "Say it in your own words and Lenore, your assistant, builds the column, or pick some starting points. You can change all of it later."
                  : "Pick some starting points, or type what you're looking for to search. You can change all of it later."
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignHCenter
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize - 1
        }
        Field {
            id: request
            Layout.fillWidth: true
            placeholderText: welcome.canAsk ? "e.g. Rust developers talking about relays, no memes" : "e.g. bitcoin mining"
            onAccepted: welcome.finish()
            Accessible.name: "What do you want to see?"
        }
        Text {
            Layout.fillWidth: true
            Layout.topMargin: 4
            visible: welcome.tags.length > 0
            text: "Popular with people you follow"
            textFormat: Text.PlainText
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Flow {
            Layout.fillWidth: true
            visible: welcome.tags.length > 0
            spacing: 8
            Repeater {
                model: welcome.tags
                Chip {
                    required property string modelData
                    text: "#" + modelData
                    checked: !!welcome.picked["#" + modelData]
                    onToggled: welcome.toggle("#" + modelData, checked)
                }
            }
        }
        Text {
            Layout.fillWidth: true
            Layout.topMargin: 4
            text: "More starting points"
            textFormat: Text.PlainText
            color: Skin.text
            font.family: Skin.bodyFont
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: welcome.fixed
                Chip {
                    required property var modelData
                    text: modelData.label
                    checked: !!welcome.picked[modelData.label]
                    onToggled: welcome.toggle(modelData.label, checked)
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 8
            spacing: 10
            Button {
                id: skip
                text: "Skip, use the starter deck"
                onClicked: { Decks.dismissWelcome(); welcome.close() }
                contentItem: Text {
                    textFormat: Text.PlainText; text: skip.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 36; color: "transparent"
                    border.width: skip.visualFocus ? 2 : 0; border.color: Skin.link }
                Accessible.description: "Notes, Conversations, Notifications and Articles"
            }
            Item { Layout.fillWidth: true }
            Button {
                id: go
                enabled: welcome.pickedCount > 0 || request.text.trim().length > 0
                text: request.text.trim().length > 0 && welcome.canAsk ? "Build it" : welcome.pickedCount > 1 ? "Add " + welcome.pickedCount + " columns" : "Add column"
                onClicked: welcome.finish()
                contentItem: Text {
                    textFormat: Text.PlainText; text: go.text; color: go.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitHeight: 36; implicitWidth: 140; radius: Skin.pill > 0 ? 18 : 0
                    color: go.enabled ? Skin.accent : "transparent"
                    border.width: go.visualFocus ? 2 : 1; border.color: go.visualFocus ? Skin.link : (go.enabled ? Skin.accent : Skin.line) }
            }
        }
    }
}
