import QtQuick
import QtQuick.Controls.Basic
import app.nevermore

// A menu in the skin: the same surface, border and type as the app's panels.
Menu {
    id: menu
    padding: 6
    implicitWidth: Math.max(200, contentWidth + leftPadding + rightPadding)
    delegate: PopItem {}
    background: Rectangle {
        implicitWidth: 200
        color: Skin.chrome === "floatingRail" ? "#160e24" : Skin.surface
        radius: Skin.chrome === "floatingRail" ? 14 : Math.max(2, Skin.radius / 2)
        border.width: Skin.borderWidth
        border.color: Skin.lineActive
    }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 90 } }
    exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: 70 } }
}
