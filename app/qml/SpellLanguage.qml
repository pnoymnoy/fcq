import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq.native

RowLayout {
    id: root
    property string label
    property string key
    property var dialog: null

    Spell { id: spell }
    Label { text: root.label; Layout.fillWidth: true; wrapMode: Text.Wrap }
    KeyComboBox {
        Layout.preferredWidth: 280
        model: spell.languages()
        textRole: "name"
        valueRole: "code"
        currentIndex: count && root.dialog ? indexOfValue(root.dialog.value(root.key) || spell.defaultLanguage()) : -1
        onActivated: root.dialog.set(root.key, currentValue)
    }
}
