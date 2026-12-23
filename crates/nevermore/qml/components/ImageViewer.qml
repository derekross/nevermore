import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// Pictures (and videos), large: fills the window over a dark backdrop.
// A post with several goes through them with the arrows, ← and →, or the
// dots below. Click outside or press Escape to close.
Popup {
    id: viewer
    /// [{url, video, trusted}] in post order. A video that isn't trusted
    /// waits for a click, as it does in the post.
    property var items: []
    property int index: 0
    property string caption: ""
    readonly property var item: items.length > 0 ? items[Math.max(0, Math.min(index, items.length - 1))] : null
    readonly property string source: item && !item.video ? item.url : ""
    readonly property bool many: items.length > 1

    /// One picture (as before).
    function show(url, text) { items = [{ url: url, video: false }]; index = 0; caption = text || ""; open() }
    /// Several: start at `at`.
    function showAll(list, at, text) { items = list; index = Math.max(0, Math.min(at, list.length - 1)); caption = text || ""; open() }
    function next() { if (many) index = (index + 1) % items.length }
    function previous() { if (many) index = (index - 1 + items.length) % items.length }

    parent: Overlay.overlay
    x: 0; y: 0
    width: parent ? parent.width : 800
    height: parent ? parent.height : 600
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Qt.rgba(0, 0, 0, 0.88) }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 140 } }
    exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: 110 } }
    onClosed: items = []

    contentItem: Item {
        focus: true
        Keys.onLeftPressed: viewer.previous()
        Keys.onRightPressed: viewer.next()

        MouseArea { anchors.fill: parent; onClicked: viewer.close() }
        Item {
            id: stage
            anchors.fill: parent
            anchors.margins: 48
            anchors.leftMargin: viewer.many ? 76 : 48
            anchors.rightMargin: viewer.many ? 76 : 48
            anchors.bottomMargin: viewer.caption.length > 0 || viewer.many ? 76 : 48

            AnimatedImage {
                id: big
                anchors.fill: parent
                visible: viewer.source.length > 0
                source: viewer.source
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                playing: viewer.opened
                smooth: true
                mipmap: true
                Accessible.role: Accessible.Graphic
                Accessible.name: (viewer.caption.length > 0 ? viewer.caption : "Picture")
                                 + (viewer.many ? ", " + (viewer.index + 1) + " of " + viewer.items.length : "")
            }
            // A video plays here, centred; one is made per video shown.
            Repeater {
                model: viewer.item && viewer.item.video ? [viewer.item.url] : []
                VideoPlayer {
                    required property string modelData
                    anchors.centerIn: parent
                    readonly property size box: fitted(parent.width, parent.height)
                    width: box.width
                    height: box.height
                    url: modelData
                    trusted: !!(viewer.item && viewer.item.trusted)
                    onScreen: viewer.opened
                }
            }
        }
        BusyIndicator { anchors.centerIn: parent; running: big.visible && big.status === Image.Loading }
        Text {
            visible: big.visible && big.status === Image.Error
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: "Couldn't load this picture"
            color: "white"; font.family: Skin.bodyFont; font.pixelSize: 14
        }

        // Previous / next.
        Repeater {
            model: viewer.many ? [-1, 1] : []
            AbstractButton {
                id: arrow
                required property int modelData
                anchors.verticalCenter: parent.verticalCenter
                x: modelData < 0 ? 14 : parent.width - width - 14
                width: 48; height: 48
                hoverEnabled: true
                focusPolicy: Qt.NoFocus
                Accessible.name: modelData < 0 ? "Previous" : "Next"
                onClicked: modelData < 0 ? viewer.previous() : viewer.next()
                background: Rectangle {
                    radius: width / 2
                    color: arrow.hovered ? Qt.rgba(1, 1, 1, 0.22) : Qt.rgba(1, 1, 1, 0.10)
                }
                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        path: arrow.modelData < 0 ? "M15 18l-6-6 6-6" : "M9 18l6-6-6-6"
                        size: 22
                        color: "white"
                        strokeWidth: 2
                    }
                }
            }
        }

        // Where you are, and the caption.
        Column {
            anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter; bottomMargin: 22 }
            spacing: 8
            Row {
                visible: viewer.many && viewer.items.length <= 12
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 8
                Repeater {
                    model: viewer.many && viewer.items.length <= 12 ? viewer.items.length : 0
                    Rectangle {
                        required property int index
                        width: 8; height: 8; radius: 4
                        color: index === viewer.index ? "white" : Qt.rgba(1, 1, 1, 0.35)
                        MouseArea { anchors.fill: parent; anchors.margins: -4; onClicked: viewer.index = parent.index }
                    }
                }
            }
            Text {
                visible: viewer.many || viewer.caption.length > 0
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(viewer.width - 96, implicitWidth)
                textFormat: Text.PlainText
                text: (viewer.many ? (viewer.index + 1) + " / " + viewer.items.length : "")
                      + (viewer.many && viewer.caption.length > 0 ? "  ·  " : "") + viewer.caption
                color: Qt.rgba(1, 1, 1, 0.8); font.family: Skin.bodyFont; font.pixelSize: 13
                elide: Text.ElideMiddle
            }
        }
        IconButton {
            anchors { top: parent.top; right: parent.right; margins: 12 }
            iconPath: Icons.close
            label: "Close"
            onClicked: viewer.close()
        }
    }
}
