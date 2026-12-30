import QtQuick
import QtQuick.Effects
import app.nevermore

// A profile picture, or the name's initial. Pictures load only when allowed
// (people you follow, or "load media from everyone"); loading tells the
// picture's server your IP.
//
// Ditto avatar shapes: when a profile sets an emoji `shape`, the picture is
// masked by that emoji's silhouette instead of the skin's circle/square.
Item {
    id: avatar
    property string url: ""
    property string name: ""
    property string shape: ""
    property bool allowed: false
    /// The picture is on its way.
    readonly property bool loading: img.status === Image.Loading
    property int size: 40
    width: size
    height: size
    // Layouts size by implicit size: without these the avatar was 0×0 in
    // the profile header's RowLayout.
    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    readonly property bool shaped: shape.length > 0
    // Masks need a GPU renderer; the software renderer gets rounded tiles.
    readonly property bool canMask: GraphicsInfo.api !== GraphicsInfo.Software

    // What gets masked: picture over a plain tile with the initial.
    Rectangle {
        id: content
        anchors.fill: parent
        visible: !avatar.canMask
        layer.enabled: avatar.canMask
        radius: avatar.canMask ? 0 : (Skin.avatarRound || avatar.shaped ? width / 2 : Math.max(2, Skin.radius / 6))
        clip: !avatar.canMask
        color: Skin.surfaceRaised
        Text {
            textFormat: Text.PlainText
            anchors.centerIn: parent
            visible: img.status !== Image.Ready
            text: (avatar.name || "?").charAt(0).toUpperCase()
            color: Skin.textMuted
            font.family: Skin.displayFont
            font.pixelSize: avatar.size * 0.45
        }
        Image {
            id: img
            anchors.fill: parent
            // Encrypted only: a picture loads without a click.
            source: avatar.allowed && avatar.url.startsWith("https://") ? avatar.url : ""
            sourceSize.width: avatar.size * 2
            sourceSize.height: avatar.size * 2
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            cache: true
            smooth: true
        }
    }

    // The mask: the skin's shape, or the emoji's alpha. A hidden layer
    // doesn't redraw when its content changes (a shape arriving late, or a
    // reused list row switching to someone with another shape), so the
    // whole mask is rebuilt for each shape.
    property Item maskItem: null
    Repeater {
        model: [avatar.shaped ? avatar.shape : ""]
        Item {
            id: mask
            required property string modelData
            width: avatar.size
            height: avatar.size
            visible: false
            layer.enabled: avatar.canMask
            layer.smooth: true
            Component.onCompleted: avatar.maskItem = mask
            Rectangle {
                anchors.fill: parent
                visible: mask.modelData.length === 0
                radius: Skin.avatarRound ? width / 2 : Math.max(2, Skin.radius / 6)
                color: "white"
            }
            Text {
                textFormat: Text.PlainText
                anchors.fill: parent
                visible: mask.modelData.length > 0
                text: mask.modelData
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                fontSizeMode: Text.Fit
                minimumPixelSize: 4
                font.pixelSize: avatar.size * 1.1
                // Color emoji are bitmap glyphs: the distance-field renderer
                // (QtRendering) can't draw them, which left a faint, useless mask.
                renderType: Text.NativeRendering
            }
        }
    }

    MultiEffect {
        anchors.fill: parent
        visible: avatar.canMask && avatar.maskItem !== null
        source: content
        maskEnabled: true
        maskSource: avatar.maskItem
        // A hard edge: with a low threshold and wide spread, fully
        // transparent mask areas let the square picture show through.
        maskThresholdMin: 0.5
        maskSpreadAtMin: 0.1
    }
}
