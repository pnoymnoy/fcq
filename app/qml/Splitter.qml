import QtQuick
import QtQuick.Controls

// KDE's style widens the handle's hit area by 6-12 px per side, stealing clicks from neighbouring
// scrollbars. This grabs only its own 5 px.
SplitView {
    Binding on font.pointSize { when: Colors.customPt > 0; value: Colors.customPt }
    id: split
    property bool locked: false
    handle: Item {
        visible: !split.locked
        implicitWidth: split.locked ? 0 : 5
        implicitHeight: split.locked ? 0 : 5
        Rectangle {
            anchors.centerIn: parent
            width: split.orientation === Qt.Horizontal ? 1 : parent.width
            height: split.orientation === Qt.Horizontal ? parent.height : 1
            color: palette.mid
        }
    }
}
