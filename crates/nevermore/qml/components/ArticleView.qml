import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Reading a long-form article (NIP-23). Text is rendered in Rust from the
// markdown (no HTML from the article); images load lazily, and only for you
// and people you follow unless "load media from everyone" is on.
Flickable {
    id: reader
    // A plain Flickable, not a ScrollView: a ScrollView keeps sideways
    // wheel and touchpad scrolling, so the deck couldn't scroll over it.
    flickableDirection: Flickable.VerticalFlick
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}
    readonly property real availableWidth: width
    contentHeight: pageBody.y + pageBody.implicitHeight + 16
    property string spec: ""
    signal linkActivated(string link)
    signal replyRequested(var note)
    clip: true
    contentWidth: availableWidth

    Article {
        id: article
        Component.onCompleted: load(reader.spec)
        onHighlighted: { reader.selection = ""; noteBox.text = ""; Actions.notify("Highlighted") }
    }
    /// Text selected in the article (one block at a time).
    property string selection: ""
    readonly property var highlights: JSON.parse(article.highlightsJson || "[]")
    readonly property color markColor: Qt.tint(Skin.surface, Qt.alpha(Skin.accent, 0.35))
    TextEdit { id: clipboard; visible: false }
    readonly property bool media: article.trusted || MediaPrefs.strangerMedia
    readonly property int measure: Math.min(availableWidth - 40, 680)

    ColumnLayout {
        id: pageBody
        width: reader.measure
        x: Math.round((reader.availableWidth - width) / 2)
        y: 16
        spacing: 12

        Text {
            textFormat: Text.PlainText
            visible: article.state !== "ready"
            Layout.fillWidth: true
            text: article.state === "missing" ? "Couldn't find this article on your relays or the author's." : "Loading the article…"
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize
            wrapMode: Text.Wrap
        }

        Image {
            visible: article.state === "ready" && reader.media && article.image.length > 0 && status !== Image.Error
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? Math.round(width * 0.45) : 0
            source: visible || (reader.media && article.image.length > 0) ? article.image : ""
            sourceSize.width: 1200
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            clip: true
        }

        Text {
            visible: article.state === "ready"
            Layout.fillWidth: true
            text: article.title
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.text
            font.family: Skin.displayFont
            font.pixelSize: Skin.titleSize
            font.weight: Skin.titleWeight
            lineHeight: 1.05
            Accessible.role: Accessible.Heading
        }

        RowLayout {
            visible: article.state === "ready"
            spacing: 10
            Avatar { size: 32; url: article.picture; shape: article.shape; name: article.author; allowed: reader.media }
            Text {
                Layout.fillWidth: true
                text: article.author + "  ·  " + new Date(article.published * 1000).toLocaleDateString(Qt.locale(), Locale.LongFormat)
                      + "  ·  " + article.minutes + " min read"
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: Skin.bodySize - 2
                TapHandler { onTapped: reader.linkActivated("profile:" + article.pubkey) }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
            }
        }

        Text {
            visible: article.state === "ready" && article.summary.length > 0
            Layout.fillWidth: true
            text: article.summary
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Skin.textMuted
            font.family: Skin.bodyFont
            font.pixelSize: Skin.bodySize + 1
            font.italic: true
        }

        Rectangle { visible: article.state === "ready"; Layout.fillWidth: true; height: 1; color: Skin.line }

        Repeater {
            model: article.state === "ready" ? JSON.parse(article.blocksJson || "[]") : []
            delegate: Loader {
                id: block
                required property var modelData
                Layout.fillWidth: true
                sourceComponent: modelData.type === "image" ? imageBlock : textBlock
                Component {
                    id: textBlock
                    // Selectable (to highlight or copy), not editable.
                    TextEdit {
                        width: block.width
                        readOnly: true
                        selectByMouse: true
                        persistentSelection: false
                        textFormat: TextEdit.RichText
                        // (TextEdit has no lineHeight: the rich text sets it.)
                        text: "<div style=\"line-height:130%\">" + block.modelData.html.split("#010203").join(Skin.link.toString())
                              .split("#0b0c0d").join(reader.markColor.toString()) + "</div>"
                        color: Skin.text
                        selectionColor: Qt.alpha(Skin.accent, 0.5)
                        selectedTextColor: Skin.text
                        wrapMode: TextEdit.Wrap
                        font.family: Skin.bodyFont
                        font.pixelSize: Skin.bodySize + 1
                        onLinkActivated: (link) => reader.linkActivated(link)
                        onSelectedTextChanged: if (selectedText.trim().length > 0 || activeFocus) reader.selection = selectedText.trim()
                        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.IBeamCursor }
                    }
                }
                Component {
                    id: imageBlock
                    Item {
                        id: imgItem
                        property bool show: reader.media
                        width: block.width
                        // Implicit height: the Loader (and the layout) size by it.
                        implicitHeight: show ? (img.status === Image.Ready && img.implicitWidth > 0 ? Math.min(img.implicitHeight * width / img.implicitWidth, 900) : 160) : 44
                        height: implicitHeight
                        Rectangle { anchors.fill: parent; visible: img.status !== Image.Ready; color: Skin.inset; radius: Skin.radius / 3 }
                        Image {
                            id: img
                            anchors.fill: parent
                            visible: imgItem.show
                            source: imgItem.show ? block.modelData.url : ""
                            sourceSize.width: 1400
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                        }
                        Text {
                            textFormat: Text.PlainText
                            anchors.centerIn: parent
                            visible: img.status !== Image.Ready
                            text: !imgItem.show ? "Show image" + (block.modelData.alt ? ": " + block.modelData.alt : "")
                                : img.status === Image.Error ? "Couldn't load the image" : "Loading image…"
                            color: imgItem.show ? Skin.textMuted : Skin.link
                            font.family: Skin.bodyFont
                            font.pixelSize: 13
                            elide: Text.ElideRight
                            width: Math.min(implicitWidth, parent.width - 20)
                        }
                        TapHandler { enabled: !imgItem.show; onTapped: imgItem.show = true }
                    }
                }
            }
        }

        // Highlights from you and your network.
        ColumnLayout {
            visible: article.state === "ready" && reader.highlights.length > 0
            Layout.fillWidth: true
            Layout.topMargin: 8
            spacing: 10
            Text {
                textFormat: Text.PlainText
                text: reader.highlights.length === 1 ? "1 highlight" : reader.highlights.length + " highlights"
                color: Skin.text
                font.family: Skin.displayFont
                font.pixelSize: Skin.bodySize + 2
                font.weight: Skin.titleWeight
            }
            Repeater {
                model: reader.highlights
                ColumnLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 3
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: quote.implicitHeight + 12
                        color: "transparent"
                        Rectangle { width: 3; height: parent.height; color: Skin.accent; radius: 1 }
                        Text {
                            id: quote
                            x: 14; y: 6
                            width: parent.width - 14
                            text: modelData.text
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            maximumLineCount: 8
                            elide: Text.ElideRight
                            color: Skin.text
                            font.family: Skin.bodyFont
                            font.pixelSize: Skin.bodySize
                            font.italic: true
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        Layout.leftMargin: 14
                        text: (modelData.mine ? "You" : modelData.name) + (modelData.comment.length > 0 ? ": " + modelData.comment : "")
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Skin.textMuted
                        font.family: Skin.bodyFont
                        font.pixelSize: 12
                        TapHandler { onTapped: reader.linkActivated("profile:" + modelData.pubkey) }
                    }
                }
            }
        }

        Flow {
            visible: article.state === "ready"
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: article.state === "ready" ? JSON.parse(article.hashtagsJson || "[]") : []
                Text {
                    textFormat: Text.PlainText
                    required property string modelData
                    text: "#" + modelData
                    color: Skin.link
                    font.family: Skin.bodyFont
                    font.pixelSize: 13
                    TapHandler { onTapped: reader.linkActivated("hashtag:" + modelData) }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
            }
        }

        RowLayout {
            visible: article.state === "ready"
            Layout.bottomMargin: 24
            spacing: 4
            Repeater {
                model: [
                    { label: "Reply", path: "M9 14 L4 9 l5 -5 M4 9 h11 a5 5 0 0 1 5 5 v6" },
                    { label: "Repost", path: "M17 2 l4 4 -4 4 M3 12 V10 a4 4 0 0 1 4 -4 h14 M7 22 l-4 -4 4 -4 M21 12 v2 a4 4 0 0 1 -4 4 H3" },
                    { label: "Like", path: "M12 21 l-8 -8 a5 5 0 0 1 7 -7 l1 1 1 -1 a5 5 0 0 1 7 7 z" },
                    { label: "Zap", path: "M13 2L4 14h7l-1 8 9-12h-7z" },
                    { label: "Copy link", path: "M10 13 a5 5 0 0 0 7 0 l3 -3 a5 5 0 0 0 -7 -7 l-1 1 M14 11 a5 5 0 0 0 -7 0 l-3 3 a5 5 0 0 0 7 7 l1 -1" }
                ].concat(article.pubkey === Session.hex ? [{ label: "Edit", path: "M4 20h4L19 9l-4-4L4 16zM14 6l4 4" }] : [])
                IconButton {
                    required property var modelData
                    implicitWidth: 34
                    implicitHeight: 34
                    iconPath: modelData.path
                    label: modelData.label
                    onClicked: {
                        if (modelData.label === "Reply") reader.replyRequested({ id: article.eventId, author: article.author, content: article.title, pubkey: article.pubkey })
                        else if (modelData.label === "Repost") Actions.repost(article.eventId)
                        else if (modelData.label === "Zap") reader.Window.window.openZap(article.pubkey, article.eventId, article.author)
                        else if (modelData.label === "Like") Actions.like(article.eventId)
                        else if (modelData.label === "Edit") reader.Window.window.editArticle(reader.spec)
                        else { clipboard.text = article.link; clipboard.selectAll(); clipboard.copy(); Actions.notify("Link copied") }
                    }
                }
            }
        }
    }

    // Highlight what you selected, with an optional comment.
    Popup {
        id: highlightBar
        parent: reader
        visible: reader.selection.length > 0 && article.state === "ready"
        closePolicy: Popup.NoAutoClose
        modal: false
        x: 12
        y: reader.height - height - 12
        width: reader.width - 24
        padding: 10
        background: Rectangle { color: Skin.surfaceRaised; radius: Skin.pill > 0 ? 16 : 2; border.width: 1; border.color: Skin.line }
        contentItem: ColumnLayout {
            spacing: 6
            Text {
                Layout.fillWidth: true
                text: "“" + reader.selection + "”"
                textFormat: Text.PlainText
                elide: Text.ElideRight
                maximumLineCount: 2
                wrapMode: Text.Wrap
                color: Skin.textMuted
                font.family: Skin.bodyFont
                font.pixelSize: 12
                font.italic: true
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    id: noteBox
                    Layout.fillWidth: true
                    placeholderText: "Add a comment (optional)"
                    placeholderTextColor: Skin.textMuted
                    color: Skin.text
                    font.family: Skin.bodyFont
                    onAccepted: article.highlight(reader.selection, text)
                    background: Rectangle { implicitHeight: 32; color: Skin.inset; radius: Skin.pill > 0 ? 16 : 2
                        border.width: noteBox.activeFocus ? 2 : 1; border.color: noteBox.activeFocus ? Skin.link : Skin.line }
                }
                Button {
                    id: hlButton
                    text: "Highlight"
                    onClicked: article.highlight(reader.selection, noteBox.text)
                    contentItem: Text {
                        textFormat: Text.PlainText; text: hlButton.text; color: Skin.onAccent; font.family: Skin.bodyFont; font.pixelSize: 13
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    background: Rectangle { implicitHeight: 32; implicitWidth: 90; radius: Skin.pill > 0 ? 16 : 0; color: Skin.accent
                        border.width: hlButton.visualFocus ? 2 : 0; border.color: Skin.link }
                }
                IconButton {
                    iconPath: "M6 6l12 12M18 6L6 18"
                    label: "Cancel"
                    onClicked: { reader.selection = ""; noteBox.text = "" }
                }
            }
            Text {
                textFormat: Text.PlainText
                visible: article.error.length > 0
                text: article.error
                color: Skin.dangerText
                font.family: Skin.bodyFont
                font.pixelSize: 12
            }
        }
    }
}
