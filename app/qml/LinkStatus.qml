import QtQuick
import QtQuick.Controls

// Hovered link's full address, so a [url=...] can't hide where it goes.
Label {
    property string link: ""
    readonly property string address: link.startsWith("user:") ? link.slice(link.indexOf("#") + 1) : link
    visible: link.startsWith("user:") ? link.includes("#") : /^[a-z][a-z0-9+.-]*:\/\//i.test(link)
    text: address
    textFormat: Text.PlainText
    elide: Text.ElideMiddle
    width: Math.min(implicitWidth, parent ? parent.width * 0.7 : implicitWidth)
    anchors.left: parent ? parent.left : undefined
    anchors.bottom: parent ? parent.bottom : undefined
    z: 1001
    padding: 4
    leftPadding: 6
    rightPadding: 6
    color: palette.toolTipText
    background: Rectangle { color: palette.toolTipBase; border.color: palette.mid }
}
