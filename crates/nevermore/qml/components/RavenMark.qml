import QtQuick
import QtQuick.Shapes
import app.nevermore

// Placeholder raven mark until the final icon (Perched or Raven head) is chosen.
Item {
    id: mark
    property int size: 32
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
        ShapePath {
            fillColor: mark.color
            strokeWidth: -1
            PathSvg { path: "M60 24L72 22L86 33L72 36L68 46L60 66L48 76L40 84L22 92L30 78L36 62L44 42Z" }
        }
    }
}
