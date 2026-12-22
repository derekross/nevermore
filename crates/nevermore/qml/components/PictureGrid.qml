import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A profile's Media tab: their picture posts (NIP-68) as a grid of squares,
// newest first. Click one to open the post. Pictures load by themselves only
// from people whose media does (Settings › Media); otherwise one button
// shows them all.
FocusScope {
    id: gallery
    property var feed: null
    property var profile: null
    /// Scrolled into the pictures: the header above can make room.
    property bool scrolled: false
    signal openPost(string id)
    property bool revealed: false
    readonly property bool allowed: revealed || MediaPrefs.strangerMedia
        || (!!profile && (profile.followed || profile.loadsMedia || profile.isMe))

    // Test hooks (--ephemeral only): --tap=picture opens the second post,
    // --tap=reveal presses "Show pictures", --tap=end scrolls to the end.
    Timer {
        readonly property string tap: gallery.Window.window && gallery.Window.window.arg ? gallery.Window.window.arg("tap") : ""
        running: tap === "picture" || tap === "reveal" || tap === "end"
        interval: 5000
        onTriggered: {
            if (tap === "reveal") gallery.revealed = true
            else if (tap === "end") grid.positionViewAtEnd()
            else { grid.currentIndex = 1; gallery.openPost(grid.currentItem.postId) }
        }
    }

    Rectangle {
        id: ask
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: visible ? askText.implicitHeight + 24 : 0
        visible: !gallery.allowed && grid.count > 0
        color: Skin.inset
        Text {
            id: askText
            anchors { left: parent.left; right: showButton.left; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 10 }
            textFormat: Text.PlainText
            text: "You don't follow this person. Loading their pictures shows the servers they're on your address."
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13; wrapMode: Text.Wrap
        }
        Button {
            id: showButton
            anchors { right: parent.right; verticalCenter: parent.verticalCenter; rightMargin: 12 }
            text: "Show pictures"
            onClicked: gallery.revealed = true
            contentItem: Text { textFormat: Text.PlainText; text: showButton.text; color: Skin.link; font.family: Skin.bodyFont; font.pixelSize: 13; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { color: "transparent"; radius: Skin.radius / 3; border.width: showButton.visualFocus ? 2 : 1; border.color: showButton.visualFocus ? Skin.link : Skin.line }
        }
    }

    GridView {
        id: grid
        anchors { left: parent.left; right: parent.right; top: ask.bottom; bottom: parent.bottom }
        // Three across, more where there's room.
        readonly property int across: Math.max(3, Math.floor(width / 220))
        cellWidth: width / across
        cellHeight: cellWidth
        clip: true
        focus: true
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        model: gallery.feed
        // Two screens from the end: the page before. (Ignored while one is
        // loading or once there are no more.)
        function more() { if (count > 0 && contentY - originY + height > contentHeight - height * 2 && gallery.feed) gallery.feed.loadOlder() }
        onCountChanged: Qt.callLater(more)
        onContentYChanged: {
            more()
            if (!gallery.scrolled && contentY - originY > 120 && contentHeight > height + 400) gallery.scrolled = true
            else if (gallery.scrolled && atYBeginning) gallery.scrolled = false
        }
        Keys.onReturnPressed: if (currentItem) gallery.openPost(currentItem.postId)

        delegate: Item {
            id: tile
            required property var model
            required property int index
            readonly property string postId: model.eventId
            readonly property var pictures: model.images || []
            readonly property var info: model.card.length > 0 ? JSON.parse(model.card) : ({})
            readonly property string first: pictures.length > 0 ? pictures[0] : ""
            /// Why it's covered: a filter of yours, or the author's own warning.
            readonly property string covered: model.hidden.length > 0 ? model.hidden : (info.warning || "")
            readonly property bool loads: covered.length === 0 && (gallery.allowed || model.autoload)
            // The original, or a copy on another of the author's servers.
            property string url: first
            property var spares: []
            property bool asked: false
            onFirstChanged: { url = first; spares = []; asked = false }
            function failed() {
                if (spares.length > 0) { url = spares[0]; spares = spares.slice(1) }
                else if (!asked && first.length > 0) { asked = true; Actions.findFallbacks(first, model.pubkey) }
            }
            Connections {
                target: Actions
                enabled: tile.asked
                function onFallbacksFound(url, json) {
                    if (url !== tile.first) return
                    const list = JSON.parse(json)
                    if (list.length > 0) { tile.url = list[0]; tile.spares = list.slice(1) }
                }
            }
            width: grid.cellWidth
            height: grid.cellHeight
            Accessible.role: Accessible.Button
            Accessible.name: "Picture post" + (info.title ? ": " + info.title : "") + (pictures.length > 1 ? ", " + pictures.length + " pictures" : "") + (covered.length > 0 ? ", " + covered : "")
            Accessible.onPressAction: gallery.openPost(postId)

            Rectangle {
                anchors { fill: parent; margins: 1 }
                color: Skin.inset
                clip: true
                Image {
                    id: picture
                    anchors.fill: parent
                    source: tile.loads ? tile.url : ""
                    visible: status === Image.Ready
                    onStatusChanged: if (status === Image.Error) tile.failed()
                    asynchronous: true
                    cache: true
                    fillMode: Image.PreserveAspectCrop
                    sourceSize.width: 600
                }
                Text {
                    anchors { fill: parent; margins: 8 }
                    visible: !picture.visible && !(tile.loads && picture.status === Image.Loading)
                    textFormat: Text.PlainText
                    text: tile.covered.length > 0 ? tile.covered : tile.loads && picture.status === Image.Error ? "Couldn't load" : (tile.info.title || tile.info.summary || "Picture")
                    color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    wrapMode: Text.Wrap; elide: Text.ElideRight; maximumLineCount: 4
                }
                // Several pictures in the post.
                Rectangle {
                    visible: tile.pictures.length > 1
                    anchors { top: parent.top; right: parent.right; margins: 6 }
                    width: many.implicitWidth + 12; height: 20; radius: 10
                    color: Qt.rgba(0, 0, 0, 0.6)
                    Text { id: many; anchors.centerIn: parent; textFormat: Text.PlainText; text: "1/" + tile.pictures.length; color: "white"; font.pixelSize: 11 }
                }
                Rectangle {
                    anchors.fill: parent
                    color: area.containsMouse ? Qt.rgba(0, 0, 0, 0.25) : "transparent"
                    border.width: grid.activeFocus && tile.GridView.isCurrentItem ? 2 : 0
                    border.color: Skin.link
                }
            }
            MouseArea {
                id: area
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: { grid.currentIndex = tile.index; gallery.openPost(tile.postId) }
            }
        }
    }
    Text {
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 24 }
        visible: grid.count === 0
        textFormat: Text.PlainText
        text: gallery.feed && gallery.feed.loading ? "Looking for pictures…" : "No picture posts yet."
        color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 14; font.italic: true
        horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap
    }
}
