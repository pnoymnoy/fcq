import QtQuick
import QtQuick.Controls

// A ScrollView so the style scrolls every list alike: Qt's own wheel animation stops after a frame
// in lists whose rows differ in height, like the chat.
ScrollView {
    Binding on font.pointSize { when: Colors.customPt > 0; value: Colors.customPt }
    // As tall as it's given, not its content: a list in a hidden layout, which nothing sizes, would
    // create every row.
    implicitHeight: 0
    // Qt's own styles scroll with Flickable's wheel handling, which stalls as above. Where the
    // style brings a wheel handler (KDE's) it stays. Elsewhere this one does wheelScrollLines per
    // notch. Shift+wheel scrolls sideways everywhere (KDE's handler pages with it, X11 turns it
    // sideways before it arrives, Wayland doesn't).
    property Component wheel: WheelHandler {
        property Flickable flick: parent as Flickable
        property bool shiftOnly: false
        acceptedModifiers: shiftOnly ? Qt.ShiftModifier : Qt.KeyboardModifierMask
        enabled: flick.contentWidth > flick.width || (!shiftOnly && flick.contentHeight > flick.height)
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: (event) => {
            const d = event.pixelDelta.y || event.angleDelta.y / 120 * Qt.styleHints.wheelScrollLines * 20
            if (event.modifiers & Qt.ShiftModifier)
                flick.contentX = Math.max(flick.originX, Math.min(flick.contentX - d, flick.originX + flick.contentWidth - flick.width))
            else
                Colors.scrollTo(flick, flick.contentY - d)
        }
    }
    Component.onCompleted: {
        wheel.createObject(contentItem, { shiftOnly: resources.length > 0 })
        contentItem.acceptedButtons = Qt.NoButton
        // KDE's style cross-fades scroll bars between two pictures on hover: halfway both are half
        // transparent and the bar dims. Switch at once, as Qt's widget styles do.
        for (const bar of [ScrollBar.vertical, ScrollBar.horizontal])
            if (bar && bar.background && bar.background.transitions) bar.background.transitions = []
    }
}
