import QtQuick
import QtQuick.Shapes

// A soft radial glow, used behind the Neon skin's glass panels.
Shape {
    id: glow
    property int size: 800
    property color color: "purple"
    width: size
    height: size
    preferredRendererType: Shape.CurveRenderer

    ShapePath {
        strokeWidth: -1
        fillGradient: RadialGradient {
            centerX: glow.size / 2; centerY: glow.size / 2
            centerRadius: glow.size / 2
            focalX: centerX; focalY: centerY
            GradientStop { position: 0; color: glow.color }
            GradientStop { position: 1; color: "transparent" }
        }
        PathRectangle { x: 0; y: 0; width: glow.size; height: glow.size }
    }
}
