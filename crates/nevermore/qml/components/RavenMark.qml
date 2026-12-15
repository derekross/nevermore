import QtQuick
import QtQuick.Shapes
import app.nevermore

// The Nevermore mark: a raven's head and beak.
// `tiled` draws the app-icon form (dark raven on an accent tile); otherwise
// the raven itself takes the accent colour, with the eye cut out.
Item {
    id: mark
    property int size: 32
    property bool tiled: false
    property color color: Skin.accent
    implicitWidth: size
    implicitHeight: size
    Accessible.role: Accessible.Graphic
    Accessible.name: "Nevermore"

    Shape {
        width: 100
        height: 100
        scale: mark.size / 100
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer

        // Tile (app-icon form only).
        ShapePath {
            fillColor: mark.tiled ? mark.color : "transparent"
            strokeWidth: -1
            PathRectangle { x: 0; y: 0; width: 100; height: 100; radius: 22 }
        }
        // Head and beak.
        ShapePath {
            fillColor: mark.tiled ? "#08070b" : mark.color
            strokeWidth: -1
            PathSvg { path: "M18 84C16 52 34 26 60 24L92 44L62 50C52 53 46 62 46 84Z" }
        }
        // Eye.
        ShapePath {
            fillColor: mark.tiled ? "#ece6f3" : Skin.bg
            strokeWidth: -1
            PathSvg { path: "M51.5 37 a4.5 4.5 0 1 0 9 0 a4.5 4.5 0 1 0 -9 0 Z" }
        }
    }
}
