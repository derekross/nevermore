pragma Singleton
import QtQuick

// The widget columns you can add (Add column › Or add a widget).
QtObject {
    readonly property var kinds: [
        { key: "summary", title: "Summary", subtitle: "What happened in your network" },
        { key: "people", title: "People to follow", subtitle: "Followed by people you follow" },
        { key: "live", title: "Live now", subtitle: "Streams and rooms in your network, and what's coming up" },
        { key: "trending", title: "Trending", subtitle: "In your network, last 24 hours" },
        { key: "stats", title: "Your week", subtitle: "What you posted and what came back" },
        { key: "readlater", title: "Read later", subtitle: "Articles you bookmarked" },
        { key: "searches", title: "Saved searches", subtitle: "New matches today" }
    ]
}
