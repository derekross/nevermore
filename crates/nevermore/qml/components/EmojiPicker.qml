import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtCore
import app.nevermore

// Pick an emoji: search by name, recently used, your custom emoji (NIP-30),
// then everything by group. `picked(text, code, url)`: text is the emoji
// itself, or ":code:" for a custom one (with its image URL).
Popup {
    id: picker
    signal picked(string text, string code, string url)
    // Only plain emoji: no custom ones (for reactions in settings).
    property bool standardOnly: false

    width: 360
    height: Math.min(400, parent && parent.Window.window ? parent.Window.window.height - 24 : 400)
    padding: 10
    // Never past the window's edges (Qt moves it inside).
    margins: 8
    // Below the button that opened it, or above when there isn't room.
    property Item anchorItem: parent
    onAboutToShow: {
        const w = anchorItem ? anchorItem.Window.window : null
        if (!w) return
        const top = anchorItem.mapToItem(null, 0, 0).y
        const below = top + anchorItem.height + 6 + height
        y = below <= w.height - 8 || top - 6 - height < 8 ? anchorItem.height + 6 : -height - 6
    }
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Skin.surfaceRaised; radius: Skin.radius / 2; border.width: 1; border.color: Skin.lineActive }

    Settings {
        id: store
        category: "emoji"
        property string recent: "[]"
    }
    readonly property var recent: {
        let all
        try { all = JSON.parse(store.recent) } catch (e) { all = [] }
        return standardOnly ? all.filter(r => !r.c) : all
    }
    property var groups: []
    readonly property var custom: {
        if (standardOnly) return []
        let all
        try { all = JSON.parse(Actions.customEmojiJson || "[]") } catch (e) { all = [] }
        const q = search.text.trim().toLowerCase()
        return q.length > 0 ? all.filter(c => c.code.toLowerCase().indexOf(q) >= 0) : all
    }

    // The groups as rows for the list: a title, then its emoji a row at a time.
    readonly property int perRow: 8
    readonly property var rows: {
        const out = []
        for (const g of groups) {
            out.push({ title: g.group })
            for (let i = 0; i < g.items.length; i += perRow) out.push({ items: g.items.slice(i, i + perRow) })
        }
        return out
    }

    function refresh() { groups = JSON.parse(Actions.emojiJson(search.text)) }
    onOpened: { search.text = ""; refresh(); if (!standardOnly) Actions.loadCustomEmoji(); search.forceActiveFocus() }

    function choose(text, code, url) {
        // Remember it (custom ones as their code and image).
        const entry = code.length > 0 ? { t: text, c: code, u: url } : { t: text }
        let all
        try { all = JSON.parse(store.recent) } catch (e) { all = [] }
        const list = [entry].concat(all.filter(r => r.t !== text)).slice(0, 16)
        store.recent = JSON.stringify(list)
        picked(text, code, url)
        close()
    }

    component Glyph: AbstractButton {
        id: g
        property string emoji: ""
        property string imageUrl: ""
        property string label: ""
        width: 38; height: 38
        hoverEnabled: true
        Accessible.name: label.length > 0 ? label : emoji
        ToolTip.visible: hovered && label.length > 0
        ToolTip.text: label
        ToolTip.delay: 600
        background: Rectangle { radius: 8; color: g.hovered || g.visualFocus ? Skin.inset : "transparent"
            border.width: g.visualFocus ? 2 : 0; border.color: Skin.link }
        contentItem: Item {
            Text { anchors.centerIn: parent; visible: g.imageUrl.length === 0; text: g.emoji; textFormat: Text.PlainText; font.pixelSize: 22 }
            // Your own emoji list: images from it load.
            Image { anchors.centerIn: parent; visible: g.imageUrl.length > 0; source: visible ? g.imageUrl : ""
                width: 26; height: 26; fillMode: Image.PreserveAspectFit; asynchronous: true; sourceSize.width: 52 }
        }
    }
    component GroupTitle: Text {
        textFormat: Text.PlainText
        color: Skin.textMuted
        font.family: Skin.bodyFont
        font.pixelSize: 12
        font.weight: Font.DemiBold
        topPadding: 6
    }

    contentItem: ColumnLayout {
        spacing: 8
        TextField {
            id: search
            Layout.fillWidth: true
            placeholderText: "Search emoji"
            placeholderTextColor: Skin.textMuted
            color: Skin.text
            font.family: Skin.bodyFont
            onTextChanged: picker.refresh()
            Keys.onReturnPressed: {
                if (picker.custom.length > 0 && search.text.length > 0) { const c = picker.custom[0]; picker.choose(":" + c.code + ":", c.code, c.url) }
                else if (picker.groups.length > 0) picker.choose(picker.groups[0].items[0].e, "", "")
            }
            background: Rectangle { implicitHeight: 34; color: Skin.inset; radius: Skin.pill > 0 ? 17 : 2
                border.width: search.activeFocus ? 2 : 1; border.color: search.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Search emoji"
        }
        // One row of the list at a time, so only what is on screen is drawn.
        ListView {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 2
            reuseItems: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            model: picker.rows
            header: ColumnLayout {
                width: body.width
                spacing: 2
                GroupTitle { text: "Recently used"; visible: search.text.length === 0 && picker.recent.length > 0 }
                Flow {
                    Layout.fillWidth: true
                    visible: search.text.length === 0
                    Repeater {
                        model: picker.recent
                        Glyph {
                            required property var modelData
                            emoji: modelData.t; imageUrl: modelData.u || ""; label: modelData.c ? ":" + modelData.c + ":" : ""
                            onClicked: picker.choose(modelData.t, modelData.c || "", modelData.u || "")
                        }
                    }
                }
                GroupTitle { text: "Your emoji"; visible: picker.custom.length > 0 }
                Flow {
                    Layout.fillWidth: true
                    Repeater {
                        model: picker.custom
                        Glyph {
                            required property var modelData
                            imageUrl: modelData.url; label: ":" + modelData.code + ":"
                            onClicked: picker.choose(":" + modelData.code + ":", modelData.code, modelData.url)
                        }
                    }
                }
                Text {
                    textFormat: Text.PlainText
                    visible: picker.groups.length === 0 && picker.custom.length === 0
                    text: "No emoji match “" + search.text + "”"
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    topPadding: 20
                }
            }
            delegate: Item {
                id: line
                required property var modelData
                width: body.width
                height: modelData.title !== undefined ? heading.implicitHeight : 38
                GroupTitle { id: heading; visible: line.modelData.title !== undefined; text: line.modelData.title || "" }
                Row {
                    visible: line.modelData.items !== undefined
                    Repeater {
                        model: line.modelData.items || []
                        Glyph {
                            required property var modelData
                            emoji: modelData.e; label: modelData.n
                            onClicked: picker.choose(modelData.e, "", "")
                        }
                    }
                }
            }
        }
    }
}
