import QtQuick
import QtQuick.Controls

TabButton {
    id: tab
    readonly property real textOpacity: checked || hovered ? 1 : 0.65
    contentItem: Label {
        text: tab.text
        elide: Text.ElideRight
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        opacity: tab.textOpacity
    }
}
