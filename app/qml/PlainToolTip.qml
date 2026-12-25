import QtQuick
import QtQuick.Controls
import fcq

// Styles' tooltips guess rich text (loading images and links from profile text), and KDE's strips
// "&word" as shortcut marks. Not `text`: KDE's style lays that out in its own label all the same.
ToolTip {
    id: tip
    property string plainText
    contentWidth: Math.min(label.implicitWidth, 360)
    delay: Desktop.toolTipDelay()
    // As AppMenu: a closed popup misses the system's theme switching.
    palette: ApplicationWindow.window?.palette ?? undefined
    contentItem: Label {
        id: label
        text: tip.plainText
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }
}
