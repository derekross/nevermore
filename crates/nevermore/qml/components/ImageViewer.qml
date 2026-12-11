import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A picture, large: fills the window over a dark backdrop. Click anywhere
// or press Escape to close.
Popup {
    id: viewer
    property string source: ""
    property string caption: ""

    function show(url, text) { source = url; caption = text || ""; open() }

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
    onClosed: source = ""

    contentItem: Item {
        MouseArea { anchors.fill: parent; onClicked: viewer.close() }
        AnimatedImage {
            id: big
            anchors.fill: parent
            anchors.margins: 48
            anchors.bottomMargin: viewer.caption.length > 0 ? 72 : 48
            source: viewer.source
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            playing: viewer.opened
            smooth: true
            mipmap: true
            Accessible.role: Accessible.Graphic
            Accessible.name: viewer.caption.length > 0 ? viewer.caption : "Picture"
        }
        BusyIndicator { anchors.centerIn: parent; running: big.status === Image.Loading }
        Text {
            visible: big.status === Image.Error
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: "Couldn't load this picture"
            color: "white"; font.family: Skin.bodyFont; font.pixelSize: 14
        }
        Text {
            visible: viewer.caption.length > 0
            anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter; bottomMargin: 28 }
            width: Math.min(parent.width - 96, implicitWidth)
            textFormat: Text.PlainText
            text: viewer.caption
            color: Qt.rgba(1, 1, 1, 0.8); font.family: Skin.bodyFont; font.pixelSize: 13
            elide: Text.ElideMiddle
        }
        IconButton {
            anchors { top: parent.top; right: parent.right; margins: 12 }
            iconPath: Icons.close
            label: "Close"
            onClicked: viewer.close()
        }
    }
}
