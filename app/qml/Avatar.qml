import QtQuick

Item {
    id: root
    property string name
    property int size: 24
    property string status: ""
    implicitWidth: size
    implicitHeight: size
    width: size
    height: size

    Image {
        anchors.fill: parent
        source: root.name ? "https://static.f-list.net/images/avatar/" + root.name.toLowerCase() + ".png" : ""
        // As many pixels as the window draws: the window's scale, not the screen's (on Wayland a
        // 150% screen reports 2).
        readonly property real pixelRatio: Window.window?.devicePixelRatio ?? 1
        sourceSize: Qt.size(root.size * pixelRatio, root.size * pixelRatio)
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
    }
    Rectangle {
        visible: root.status !== ""
        width: Math.max(13, Math.round(root.size * 0.6))
        height: width
        radius: width / 2
        color: palette.window
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: -2
        StatusIcon { status: root.status; size: parent.width }
    }
}
