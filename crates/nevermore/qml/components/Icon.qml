import QtQuick
import QtQuick.Shapes

// A stroke icon drawn from an SVG path on a 24×24 grid.
Item {
    id: icon
    property string path: ""
    property color color: "white"
    property real strokeWidth: 1.6
    property int size: 18
    implicitWidth: size
    implicitHeight: size

    Shape {
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: icon.size / 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: icon.color
            strokeWidth: icon.strokeWidth
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.path }
        }
    }
}
