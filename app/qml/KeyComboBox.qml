import QtQuick
import QtQuick.Controls

// The open list follows typing: the selection moves to the first item starting with the typed text.
// Qt's key search only works on the closed box; KDE's style opens a Menu, which ignores typed text.
ComboBox {
    id: box
    // As wide as its longest choice (FluentWinUI3 sizes it by the shown one, cutting it off).
    implicitContentWidthPolicy: ComboBox.WidestText
    // Only a Menu has itemAt.
    readonly property bool menuList: popup.itemAt !== undefined
    property string typed: ""
    Timer { id: forget; interval: 1000; onTriggered: box.typed = "" }
    function typeAhead(text) {
        typed += text.toLowerCase()
        forget.restart()
        for (let i = 0; i < count; ++i)
            if (textAt(i).toLowerCase().startsWith(typed)) { popup.currentIndex = i; return true }
        return false
    }
    popup.onOpened: if (menuList) popup.contentItem.forceActiveFocus()
    popup.onClosed: typed = ""
    Connections {
        enabled: box.menuList
        target: box.popup.contentItem.Keys
        function onPressed(event) {
            if (event.text >= " " && (event.modifiers & ~Qt.ShiftModifier) === 0)
                event.accepted = box.typeAhead(event.text)
        }
    }
}
