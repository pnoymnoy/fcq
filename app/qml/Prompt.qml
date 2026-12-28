import QtQuick
import QtQuick.Controls
import fcq

Dialog {
    id: prompt
    property bool separate: false
    // The window's palette as it is now, not as when it was last open (see AppMenu).
    palette: ApplicationWindow.window?.palette ?? undefined
    popupType: separate ? Popup.Window : Popup.Item
    function open() { if (separate) Desktop.openWindow(prompt); else visible = true }
    anchors.centerIn: parent
    modal: true
    focus: true
    onAboutToShow: if (separate) {
        enter = null; exit = null; dim = false; topInset = bottomInset = leftInset = rightInset = 0
        if (Qt.platform.os === "windows") background.visible = false
        if (contentItem.Window.window) contentItem.Window.window.color = Qt.binding(() => palette.window)
    }
}
