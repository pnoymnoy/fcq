import QtQuick
import QtQuick.Controls

// The style lays buttons out in a ListView, which keeps a hidden button's slot and pushed the
// others off the corner. This skips hidden ones.
DialogButtonBox {
    id: box
    contentItem: Row {
        spacing: box.spacing
        Repeater { model: box.contentModel }
    }
    // The style takes this from its ListView only. It places the row against the right edge.
    contentWidth: contentItem.implicitWidth
}
