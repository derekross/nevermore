import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import app.nevermore

// Start an audio room you host, on Nests' servers: now, or scheduled for
// later. Name, a line about it, a cover image and hashtags.
Popup {
    id: dlg
    signal started(string address)
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: Math.round(parent.height * 0.18)
    width: Math.min(520, parent.width - 48)
    modal: true
    focus: true
    padding: 20
    property string presetTitle: ""
    /// Open with a name already filled in (from the composer).
    function openWith(name) { presetTitle = name; open() }
    onOpened: {
        title.text = presetTitle; presetTitle = ""; summary.text = ""; cover.text = ""; tags.text = ""
        later = false; problem = ""
        const t = new Date(Date.now() + 3600000)
        day.text = isoDate(t); time.text = String(t.getHours()).padStart(2, "0") + ":00"
        title.forceActiveFocus()
    }
    property bool later: false
    property string problem: ""
    function isoDate(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    /// "YYYY-MM-DD" + "HH:MM" in this computer's time zone -> unix seconds, or -1.
    function toUnix(date, hm) {
        const d = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date.trim()), t = /^(\d{1,2}):(\d{2})$/.exec(hm.trim())
        if (!d || !t || +t[1] > 23 || +t[2] > 59) return -1
        const v = new Date(+d[1], +d[2] - 1, +d[3], +t[1], +t[2])
        return isNaN(v.getTime()) || v.getMonth() !== +d[2] - 1 ? -1 : Math.floor(v.getTime() / 1000)
    }
    function start() {
        problem = ""
        let when = 0
        if (later) {
            when = toUnix(day.text, time.text)
            if (when < 0) { problem = "Write the date as YYYY-MM-DD and the time as HH:MM"; return }
            if (when <= Date.now() / 1000) { problem = "That time has passed. Pick a later one, or start now"; return }
        }
        Actions.startRoom(title.text, summary.text, cover.text.trim(), tags.text, when)
    }
    Writer {
        id: uploader
        onUploaded: (url, purpose) => cover.text = url
    }
    FileDialog {
        id: coverPicker
        title: "Choose a cover image"
        nameFilters: ["Images (*.jpg *.jpeg *.png *.gif *.webp *.avif)", "All files (*)"]
        onAccepted: uploader.upload(selectedFile.toString(), "cover")
    }
    component Field: TextField {
        id: f
        Layout.fillWidth: true
        placeholderTextColor: Skin.textMuted
        color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
        background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.radius / 3
            border.width: f.activeFocus ? 2 : 1; border.color: f.activeFocus ? Skin.link : Skin.line }
    }
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.55) }
    background: Rectangle { color: Skin.surface; radius: Skin.radius; border.width: Skin.borderWidth; border.color: Skin.lineActive }

    Connections {
        target: Actions
        function onRoomStarted(address) { dlg.close(); dlg.started(address) }
    }

    contentItem: ColumnLayout {
        spacing: 12
        Text { textFormat: Text.PlainText; text: dlg.later ? "Schedule an audio room" : "Start an audio room"; color: Skin.text; font.family: Skin.displayFont; font.pixelSize: Skin.titleSize - 4; font.weight: Skin.titleWeight }
        Text {
            textFormat: Text.PlainText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: dlg.later
                  ? "Scheduled rooms show as upcoming, with their start time. Open the room when it's time and press Go live."
                  : "Live now, hosted by you on Nests' servers (moq.nostrnests.com). Anyone with the link can listen; you choose who speaks."
            color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 13
        }
        TextField {
            id: title
            Layout.fillWidth: true
            placeholderText: "What's it about?"
            placeholderTextColor: Skin.textMuted
            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
            background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.radius / 3
                border.width: title.activeFocus ? 2 : 1; border.color: title.activeFocus ? Skin.link : Skin.line }
            onAccepted: go.clicked()
            Accessible.name: "Room name"
        }
        TextField {
            id: summary
            Layout.fillWidth: true
            placeholderText: "A line about it (optional)"
            placeholderTextColor: Skin.textMuted
            color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
            background: Rectangle { implicitHeight: 38; color: Skin.inset; radius: Skin.radius / 3
                border.width: summary.activeFocus ? 2 : 1; border.color: summary.activeFocus ? Skin.link : Skin.line }
            Accessible.name: "Room description"
        }
        // Cover image: upload one or paste its address.
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.preferredWidth: 96
                Layout.preferredHeight: 54
                radius: Skin.radius / 3
                color: Skin.inset
                border.width: 1
                border.color: Skin.line
                clip: true
                Image {
                    id: coverPreview
                    anchors.fill: parent
                    // Your own image (uploaded or typed by you).
                    source: /^https:\/\//.test(cover.text.trim()) ? cover.text.trim() : ""
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    visible: status === Image.Ready
                }
                Text { anchors.centerIn: parent; visible: !coverPreview.visible; textFormat: Text.PlainText
                    text: uploader.busy ? "…" : "Cover"; color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12 }
            }
            Field { id: cover; placeholderText: "Cover image URL (optional)"; Accessible.name: "Cover image address" }
            Button {
                id: upBtn
                text: uploader.busy ? "Uploading…" : "Upload"
                enabled: !uploader.busy
                onClicked: coverPicker.open()
                Accessible.name: "Upload a cover image"
                contentItem: Text {
                    textFormat: Text.PlainText; text: upBtn.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 13
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 84; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: upBtn.visualFocus ? 2 : 1; border.color: upBtn.visualFocus ? Skin.link : Skin.line }
            }
        }
        Text {
            visible: uploader.error.length > 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: uploader.error
            color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12
        }
        Field { id: tags; placeholderText: "Hashtags (optional): nostr, music"; Accessible.name: "Hashtags" }
        // When: now, or a date and time.
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Chip { text: "Now"; checked: !dlg.later; onClicked: dlg.later = false; implicitHeight: 30 }
            Chip { text: "Schedule for later"; checked: dlg.later; onClicked: dlg.later = true; implicitHeight: 30 }
            Item { Layout.fillWidth: true }
        }
        RowLayout {
            visible: dlg.later
            Layout.fillWidth: true
            spacing: 8
            Field { id: day; Layout.fillWidth: false; Layout.preferredWidth: 130; placeholderText: "YYYY-MM-DD"; inputMask: "9999-99-99;_"
                Accessible.name: "Start date" }
            Field { id: time; Layout.fillWidth: false; Layout.preferredWidth: 80; placeholderText: "HH:MM"; Accessible.name: "Start time" }
            Text {
                Layout.fillWidth: true
                readonly property string tz: Actions.localTimeZone()
                text: "Times are in " + (tz.length > 0 ? tz : "your time zone")
                textFormat: Text.PlainText; elide: Text.ElideRight
                color: Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 12
            }
        }
        Text {
            visible: dlg.problem.length > 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: dlg.problem
            color: Skin.dangerText; font.family: Skin.bodyFont; font.pixelSize: 12
        }
        RowLayout {
            Layout.alignment: Qt.AlignRight
            spacing: 10
            Button {
                id: cancel
                text: "Cancel"
                onClicked: dlg.close()
                contentItem: Text {
                    textFormat: Text.PlainText; text: cancel.text; color: Skin.text; font.family: Skin.bodyFont; font.pixelSize: 14
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 90; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0; color: "transparent"
                    border.width: cancel.visualFocus ? 2 : 1; border.color: cancel.visualFocus ? Skin.link : Skin.line }
            }
            Button {
                id: go
                text: Actions.busy ? (dlg.later ? "Scheduling…" : "Starting…") : (dlg.later ? "Schedule room" : "Start room")
                enabled: title.text.trim().length > 0 && !Actions.busy && !uploader.busy
                onClicked: if (enabled) dlg.start()
                contentItem: Text {
                    textFormat: Text.PlainText; text: go.text; color: go.enabled ? Skin.onAccent : Skin.textMuted; font.family: Skin.bodyFont; font.pixelSize: 14; font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                background: Rectangle { implicitWidth: 110; implicitHeight: 38; radius: Skin.pill > 0 ? 19 : 0
                    color: go.enabled ? Skin.accent : Skin.surfaceRaised; border.width: go.visualFocus ? 2 : 0; border.color: Skin.link }
            }
        }
    }
}
