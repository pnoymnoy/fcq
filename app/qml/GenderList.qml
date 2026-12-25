import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root
    property string label
    property string key
    /// The Settings dialog (value/set/own). Set last.
    property var dialog: null
    readonly property var hidden: dialog ? dialog.value(key) ?? [] : []
    readonly property string about: dialog?.schema.settings.find(s => s.key === key)?.description ?? ""

    Label { text: root.label; font.bold: !!root.dialog && root.dialog.mine && root.dialog.own(root.key); wrapMode: Text.Wrap; Layout.fillWidth: true }
    Flow {
        Layout.fillWidth: true
        spacing: 4
        Repeater {
            model: ["Male", "Female", "Herm", "Male-Herm", "Shemale", "Cunt-boy", "Transgender", "None"]
            CheckBox {
                required property string modelData
                text: modelData
                ToolTip.text: root.about; Accessible.description: root.about
                checked: root.hidden.includes(modelData)
                onToggled: root.dialog.set(root.key, checked ? root.hidden.concat([modelData]) : root.hidden.filter(g => g !== modelData))
            }
        }
    }
}
