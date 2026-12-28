import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

Dialog {
    id: appDialog
    // Palette as it is now, not as when last open (see AppMenu).
    palette: ApplicationWindow.window?.palette ?? undefined
    required property var client
    property size windowSize: Qt.size(0, 0)
    property size fits: Qt.size(0, 0)
    // For wrapped text, in an Item without an implicit width: text following the dialog's own width
    // loops FluentWinUI3's Dialog, and one's implicit width is the unwrapped line, widening the window.
    readonly property real textWidth: Math.min(parent ? parent.width - 40 : 460, 460) - leftPadding - rightPadding
    Binding on implicitWidth { when: appDialog.fits.width > 0; value: Math.min(appDialog.parent ? appDialog.parent.width - 80 : appDialog.fits.width, appDialog.fits.width) }
    Binding on implicitHeight { when: appDialog.fits.height > 0; value: Math.min(appDialog.parent ? appDialog.parent.height - 80 : appDialog.fits.height, appDialog.fits.height) }
    // The start-up value: Qt leaves a dialog's contents where they were over the chat when it next
    // opens as a window.
    readonly property bool separate: client.startupSettings.separate_windows === true
    readonly property size least: {
        let w = 0, h = 0
        for (const c of contentChildren) if (c.visible) { w = Math.max(w, c.Layout.minimumWidth); h = Math.max(h, c.Layout.minimumHeight) }
        return Qt.size(Math.max(w + leftPadding + rightPadding, implicitHeaderWidth, implicitFooterWidth),
                       h + topPadding + bottomPadding + (implicitHeaderHeight > 0 ? implicitHeaderHeight + spacing : 0) + (implicitFooterHeight > 0 ? implicitFooterHeight + spacing : 0))
    }
    popupType: separate ? Popup.Window : Popup.Item
    function open() { if (separate) Desktop.openWindow(appDialog); else visible = true }
    modal: !separate
    closePolicy: separate ? Popup.CloseOnEscape : Popup.CloseOnEscape | Popup.CloseOnPressOutside
    focus: true
    parent: Overlay.overlay
    anchors.centerIn: parent
    // The contents' size can change as the window maps, so it's asked for again once opened.
    property size asked: Qt.size(0, 0)
    property size settled: Qt.size(0, 0)
    function applySize() {
        if (asked.width > 0) width = Math.max(asked.width, implicitWidth)
        if (asked.height > 0) height = Math.max(asked.height, implicitHeight)
    }
    onAboutToShow: {
        if (!separate) return
        const kept = objectName ? client.dialogSize(objectName).split(",").map(Number) : []
        asked = kept.length === 2 && kept[0] >= 150 && kept[1] >= 150 ? Qt.size(kept[0], kept[1]) : windowSize
        settled = Qt.size(0, 0)
        applySize()
        // Windows: the window's own colour is the background, as native dialogs: FluentWinUI3's
        // panel has rounded corners and a border. Hidden here, not when made (a profile window
        // shared by two tabs crashed). Qt makes the window transparent, which Windows shows white;
        // KDE's style draws a plain one.
        if (Qt.platform.os === "windows") background.visible = false
        const win = contentItem.Window.window
        if (win) {
            win.color = Qt.binding(() => palette.window)
            win.minimumWidth = Qt.binding(() => Math.ceil(least.width))
            win.minimumHeight = Qt.binding(() => Math.ceil(least.height))
        }
    }
    onOpened: if (separate) { Qt.callLater(applySize); settle.restart() }
    Timer { id: settle; interval: 500; onTriggered: appDialog.settled = Qt.size(appDialog.width, appDialog.height) }
    // Once the window is gone Qt resets the dialog to a tiny size, which was saved as the user's.
    property size leaving: Qt.size(0, 0)
    onAboutToHide: leaving = Qt.size(width, height)
    onClosed: {
        settle.stop()
        const w = Math.round(leaving.width), h = Math.round(leaving.height)
        if (separate && objectName && settled.width > 0 && (w !== Math.round(settled.width) || h !== Math.round(settled.height))
                && w >= implicitWidth && h >= implicitHeight)
            client.setDialogSize(objectName, w, h)
    }
    Component.onCompleted: {
        if (header && "textFormat" in header) header.textFormat = Text.PlainText
        // No fade-in (it would map the window blank first), no room for a shadow (FluentWinUI3's 32 px
        // showed as a white border), no dimming of other windows (white in high contrast).
        if (separate) { enter = null; exit = null; dim = false; topInset = bottomInset = leftInset = rightInset = 0 }
    }
}
