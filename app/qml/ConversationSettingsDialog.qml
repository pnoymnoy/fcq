import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A private conversation's settings are the character's. A channel's are for all characters, and a
// character may have its own values of them.
AppDialog {
    id: dlg
    objectName: "convsettings"
    property string key: ""
    property string name: ""
    readonly property bool channel: key.startsWith("#")
    /// Channels: 0 the settings for all characters, 1 the character's own (kept while FCQ runs).
    property int scope: 0
    readonly property bool mine: channel && scope === 1
    /// `{mine, shared, overridden}` (ChatClient.conversationSettings).
    property var current: ({ mine: {}, shared: {}, overridden: [] })

    function openFor(key, name) {
        dlg.key = key
        dlg.name = name
        reload()
        open()
    }
    function reload() { current = JSON.parse(client.conversationSettings(key) || "{}") }
    function value(field) { return (channel && !mine ? current.shared : current.mine)[field] }
    function own(field) { return channel && current.overridden.indexOf(field) >= 0 }
    function set(field, v) {
        if (mine && v === "default") client.clearConversationOverride(key, field)
        else client.setConversationSetting(key, field, v, mine)
        reload()
    }
    /// The choices for a tri-state field. Default shows what it follows.
    function tri(field) {
        const shared = channel && mine ? current.shared[field] : "default"
        const on = shared !== "default" ? shared === "true"
            : field === "notify" ? !channel : client.settings[field] === true
        return [{ value: "default", text: on ? qsTr("Default (On)") : qsTr("Default (Off)") }, { value: "true", text: qsTr("On") }, { value: "false", text: qsTr("Off") }]
    }

    title: qsTr("Settings for %1").arg(name)
    implicitWidth: 480
    standardButtons: Dialog.Close

    component Field: ColumnLayout {
        id: f
        required property string field
        required property string label
        /// `tri`, `switch` or `words`.
        property string type: "tri"
        readonly property var value: dlg.value(field)
        readonly property bool own: dlg.own(field)
        readonly property bool bold: dlg.mine && own
        Layout.fillWidth: true
        RowLayout {
            Layout.fillWidth: true
            Label { visible: f.type !== "switch"; text: f.label; font.bold: f.bold; wrapMode: Text.Wrap; Layout.fillWidth: true }
            CheckBox {
                visible: f.type === "switch"
                Layout.fillWidth: true
                text: f.label
                font.bold: f.bold
                checked: f.value === true
                onToggled: dlg.set(f.field, checked)
            }
            KeyComboBox {
                visible: f.type === "tri"
                textRole: "text"
                valueRole: "value"
                // A model of its own, built once: only the Default entry's text follows what
                // Default means, so a change doesn't reset the box.
                model: ListModel { id: choices }
                readonly property string defaultText: dlg.tri(f.field)[0].text
                onDefaultTextChanged: if (choices.count) choices.setProperty(0, "text", defaultText)
                Component.onCompleted: { for (const t of dlg.tri(f.field)) choices.append(t) }
                readonly property int stored: Math.max(0, ["default", "true", "false"].indexOf(f.value))
                currentIndex: stored
                // Back to what was stored: a refused pick leaves the value as it was, which
                // wouldn't run the binding again (the box kept showing the pick).
                onActivated: { dlg.set(f.field, currentValue); currentIndex = Qt.binding(() => stored) }
            }
            Scope.Undo {
                visible: f.bold
                onClicked: { client.clearConversationOverride(dlg.key, f.field); dlg.reload() }
            }
        }
        TextField {
            visible: f.type === "words"
            Layout.fillWidth: true
            text: f.type === "words" ? (f.value ?? []).join(", ") : ""
            onEditingFinished: dlg.set(f.field, text.split(",").map(w => w.trim()).filter(w => w))
        }
        Scope.Overridden {
            dialog: dlg
            visible: dlg.channel && !dlg.mine && f.own
            value: {
                const v = dlg.current.mine[f.field]
                return f.type === "tri" ? dlg.tri(f.field).find(t => t.value === v)?.text ?? "" : f.type === "switch" ? (v ? qsTr("on") : qsTr("off")) : (v ?? []).join(", ") || qsTr("none")
            }
        }
    }

    contentHeight: column.implicitHeight
    ColumnLayout {
        id: column
        width: parent.width
        Scope.Bar { dialog: dlg; visible: dlg.channel }
        Scope.Note { dialog: dlg }
        Field { field: "notify"; label: qsTr("Notify for messages") }
        Field { enabled: dlg.channel || dlg.value("notify") === "false"; field: "highlight"; label: qsTr("Notify for messages containing your name") }
        Field { enabled: dlg.channel || dlg.value("notify") === "false"; field: "default_highlights"; label: qsTr("Use global highlight words"); type: "switch" }
        Field { enabled: dlg.channel || dlg.value("notify") === "false"; field: "highlight_words"; label: qsTr("Custom highlight notify words (comma-separated)"); type: "words" }
        Field { visible: dlg.channel; field: "join_messages"; label: qsTr("Display join/leave messages") }
    }
}
