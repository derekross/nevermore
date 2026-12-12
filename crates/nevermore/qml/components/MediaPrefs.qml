pragma Singleton
import QtQuick
import QtCore

// Media settings (Settings › Media), kept on this machine.
QtObject {
    id: prefs
    property alias autoplayGifs: store.autoplayGifs
    property alias autoplayVideos: store.autoplayVideos
    // Videos start muted; unmuting one remembers "start with sound" for next time.
    property alias videoMuted: store.videoMuted
    // Load pictures and media from people you don't follow (tells their servers your IP).
    property alias strangerMedia: store.strangerMedia
    /// Show people's Ditto profile themes in their profile header.
    property alias profileThemes: store.profileThemes
    /// Play live streams with libmpv (when this build has it).
    property alias mpvLive: store.mpvLive
    // The one video allowed to play right now (others pause).
    property string playing: ""

    property Settings store: Settings {
        id: store
        category: "media"
        property bool autoplayGifs: true
        property bool autoplayVideos: true
        property bool videoMuted: true
        property bool profileThemes: true
        property bool strangerMedia: false
        property bool mpvLive: false
    }
}
