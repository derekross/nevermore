import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.nevermore

// Images attached to a note. Loading an image tells its server your IP, so
// images only load on their own from people you follow (and yourself);
// anyone else's wait behind a "Show" button.
ColumnLayout {
    id: strip
    property var images: []
    property bool autoload: false
    property bool revealed: false
    spacing: 6
    visible: images.length > 0

    function hostOf(url) { const m = /^https?:\/\/([^\/]+)/.exec(url); return m ? m[1] : "an unknown server" }

    Repeater {
        model: strip.images
        Item {
            required property string modelData
            Layout.fillWidth: true
            Layout.preferredHeight: loaded ? Math.min(360, Math.max(120, img.implicitHeight * (width / Math.max(1, img.implicitWidth)))) : 56
            readonly property bool loaded: strip.autoload || strip.revealed

            Image {
                id: img
                anchors.fill: parent
                visible: parent.loaded
                source: parent.loaded ? parent.modelData : ""
                asynchronous: true
                cache: true
                fillMode: Image.PreserveAspectCrop
                sourceSize.width: 900
                Accessible.role: Accessible.Graphic
                Accessible.name: "Image from " + strip.hostOf(parent.modelData)
                Rectangle {
                    anchors.fill: parent
                    visible: img.status !== Image.Ready
                    color: Skin.surfaceRaised
                    Text {
                        anchors.centerIn: parent
                        text: img.status === Image.Error ? "Couldn't load the image" : "Loading…"
                        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    }
                }
            }

            Button {
                id: reveal
                anchors.fill: parent
                visible: !parent.loaded
                text: "Image from " + strip.hostOf(parent.modelData) + "  ·  Show"
                onClicked: strip.revealed = true
                contentItem: Text { text: reveal.text; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter; elide: Text.ElideMiddle }
                background: Rectangle { color: Skin.inset; radius: Skin.radius / 3
                    border.width: reveal.visualFocus ? 2 : 1; border.color: reveal.visualFocus ? Skin.link : Skin.line }
            }
        }
    }
}
