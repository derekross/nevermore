import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import QtCore
import app.nevermore

// See the picture of your web of trust before it goes anywhere: post it, or
// save it as a file.
Popup {
    id: share
    signal post(string file, string text)
    required property Constellation web
    property alias sky: picture.sky
    property alias stars: picture.stars
    property alias yaw: picture.yaw
    property alias pitch: picture.pitch
    property bool faces: false
    property bool making: false
    property string problem: ""

    // The pictures of other people are off each time.
    function show() { faces = false; making = false; problem = ""; slow.stop(); patient = true; open() }

    parent: Overlay.overlay
    anchors.centerIn: parent
    readonly property real side: Math.max(200, Math.min(640, parent.width - 96, parent.height - 230))
    modal: true
    focus: true
    padding: 20
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.7) }
    background: Rectangle {
        color: Skin.chrome === "floatingRail" ? "#120c1e" : Skin.surface
        radius: Skin.radius
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }

    // A picture that never arrives doesn't hold this up for long.
    property bool patient: true
    readonly property bool waiting: picture.loading && patient
    onWaitingChanged: if (waiting) slow.restart()
    Timer { id: slow; interval: 10000; onTriggered: share.patient = false }
    onFacesChanged: patient = true

    /// Make the PNG, save it to `file` (a path or a file URL), then `done`.
    function make(file, done) {
        making = true
        problem = ""
        // The size asked for is in the display's units: 2160 pixels whatever its scale
        // (before Qt 6.11 the scale isn't known here, and the picture is that much larger).
        const scaling = picture.Window.window.devicePixelRatio || 1
        const started = picture.grabToImage(r => {
            const ok = r.saveToFile(file)
            share.making = false
            if (ok) done(); else share.problem = "Couldn't save the picture there."
        }, Qt.size(picture.width / scaling, picture.height / scaling))
        if (!started) { making = false; problem = "Couldn't make the picture." }
    }
    function postIt() {
        const file = web.pictureFile()
        if (file.length === 0) { problem = "Couldn't make the picture."; return }
        make(file, () => { share.close(); share.post(file, "My web of trust in Nevermore" + (picture.ranked ? ", ranked by TrustR." : ".")) })
    }
    // Test hook.
    function testSave(path) { testTimer.path = path; testTimer.start() }
    Timer { id: testTimer; property string path: ""; interval: 1500; onTriggered: if (path === "post") share.postIt(); else share.make(path, () => console.info("saved the picture")) }

    component Action: Button {
        id: a
        property bool main: false
        opacity: enabled ? 1 : 0.5
        contentItem: Text {
            textFormat: Text.PlainText; text: a.text; color: a.main ? Skin.onAccent : Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        background: Rectangle { implicitHeight: 36; implicitWidth: 92; radius: Skin.pill > 0 ? 18 : 0; color: a.main ? Skin.accent : "transparent"
            border.width: a.visualFocus ? 2 : a.main ? 0 : 1; border.color: a.visualFocus ? Skin.link : Skin.line }
    }

    contentItem: ColumnLayout {
        spacing: 14
        Item {
            Layout.preferredWidth: share.side
            Layout.preferredHeight: share.side
            Layout.alignment: Qt.AlignHCenter
            clip: true
            Accessible.role: Accessible.Graphic
            Accessible.name: "A picture of your web of trust"
            ConstellationPicture {
                id: picture
                faces: share.faces
                transformOrigin: Item.TopLeft
                scale: share.side / width
            }
            Rectangle { anchors.fill: parent; color: "transparent"; border.width: 1; border.color: Skin.line }
        }
        Toggle { text: "Add top people's pictures"; checked: share.faces; onToggled: share.faces = checked }
        Text {
            Layout.maximumWidth: share.side
            visible: text.length > 0
            text: share.problem.length > 0 ? share.problem : share.waiting ? "Loading pictures…" : Actions.uploading ? "Another upload is still going." : ""
            textFormat: Text.PlainText; wrapMode: Text.Wrap
            color: share.problem.length > 0 ? Skin.dangerText : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
        }
        RowLayout {
            spacing: 8
            Item { Layout.fillWidth: true }
            Action { text: "Cancel"; onClicked: share.close() }
            Action { text: "Save…"; enabled: !share.making && !share.waiting; onClicked: saver.open() }
            Action { text: "Post…"; main: true; enabled: !share.making && !share.waiting && !Actions.uploading; onClicked: share.postIt() }
        }
    }

    FileDialog {
        id: saver
        title: "Save the picture"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "png"
        nameFilters: ["PNG picture (*.png)"]
        currentFolder: StandardPaths.writableLocation(StandardPaths.PicturesLocation)
        selectedFile: currentFolder + "/web-of-trust.png"
        onAccepted: share.make(selectedFile, () => { share.close(); Actions.notify("Picture saved") })
    }
}
