import QtQuick
import fcq

Item {
    property string status
    property int size: 16
    implicitWidth: size
    implicitHeight: size
    Image {
        anchors.fill: parent
        readonly property real pixelRatio: Window.window?.devicePixelRatio ?? 1
        sourceSize: Qt.size(parent.size * pixelRatio, parent.size * pixelRatio)
        source: Colors.statusIcon(parent.status)
        opacity: Colors.statusOpacity(parent.status)
    }
}
