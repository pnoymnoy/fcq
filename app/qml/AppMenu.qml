import QtQuick.Controls

/// Open it with `openAtPointer()`: Qt drops a `popup()` while the menu still fades out after
/// closing (KDE's style).
Menu {
    // As wide as its widest item, like KDE's style (FluentWinUI3's stays 200 px and cuts longer
    // items off).
    implicitWidth: {
        let widest = 0
        for (let i = 0; i < count; ++i) widest = Math.max(widest, itemAt(i)?.implicitWidth ?? 0)
        return Math.max(implicitBackgroundWidth + leftInset + rightInset, widest + leftPadding + rightPadding)
    }
    // Qt passes a palette change only to open popups: reopened, a menu would keep the old one. Not
    // in a dialog's own window.
    palette: ApplicationWindow.window?.palette ?? undefined
    // Stays a popup inside the window: Popup.Window put every right-click menu at its owner item's
    // bottom-left on Wayland (Qt anchors a menu window to its parent item there, xdg_positioner).
    property bool reopen: false
    function openAtPointer() {
        if (visible && !opened) reopen = true
        else popup()
    }
    onClosed: if (reopen) { reopen = false; popup() }
}
