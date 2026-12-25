import QtQuick
import QtQuick.Layouts

AppDialog {
    id: screen
    property alias view: loader
    property alias sourceComponent: loader.sourceComponent
    width: separate ? 1000 : parent.width - 40
    height: separate ? 760 : parent.height - 40
    padding: 0
    header: null
    onAboutToShow: loader.active = true
    Loader {
        id: loader
        anchors.fill: parent
        active: false
        focus: true
        Layout.minimumWidth: (item as Item)?.Layout.minimumWidth ?? 0
        Layout.minimumHeight: (item as Item)?.Layout.minimumHeight ?? 0
    }
}
