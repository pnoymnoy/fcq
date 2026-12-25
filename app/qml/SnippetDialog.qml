import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

AppDialog {
    id: dlg
    objectName: "snippets"
    required property var target
    required property var host
    /// `stored` is false for the one new row being edited.
    readonly property var groups: [own, everyone]

    ListModel { id: own }
    ListModel { id: everyone }

    function openNow(text) {
        own.clear()
        everyone.clear()
        for (const s of JSON.parse(client.snippets()))
            (s.all ? everyone : own).append({ text: s.text, editing: false, stored: true })
        if (text !== undefined) addNew(text)
        open()
    }
    function addNew(text) {
        if (!hasNew()) own.append({ text: text, editing: true, stored: false })
    }
    function hasNew() { return groups.some(m => { for (let i = 0; i < m.count; ++i) if (!m.get(i).stored) return true; return false }) }
    function indexIn(model, i) { return model.get(i).stored ? i : -1 }
    function commit(model, i, text, toAll) {
        const all = model === everyone
        client.saveSnippet(all, indexIn(model, i), text, toAll)
        if (all === toAll) {
            model.set(i, { text: text, editing: false, stored: true })
        } else {
            model.remove(i)
            const to = toAll ? everyone : own
            const unsaved = to.count > 0 && !to.get(to.count - 1).stored
            to.insert(unsaved ? to.count - 1 : to.count, { text: text, editing: false, stored: true })
        }
    }
    function remove(model, i) {
        if (model.get(i).stored) client.saveSnippet(model === everyone, i, "", false)
        model.remove(i)
    }
    function insert(text) {
        const a = target.selectionStart
        if (target.selectionEnd > a) target.remove(a, target.selectionEnd)
        target.insert(a, text)
        target.cursorPosition = a + text.length
        close()
        target.forceActiveFocus()
    }

    fits: Qt.size(560, 600)
    title: qsTr("Snippets")
    standardButtons: Dialog.Close

    ColumnLayout {
        anchors.fill: parent
        ScrollArea {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width - 14
                spacing: 10
                Repeater {
                    model: dlg.groups
                    ColumnLayout {
                        id: group
                        required property var modelData
                        Layout.fillWidth: true
                        visible: modelData.count > 0
                        Label { text: group.modelData === everyone ? qsTr("All characters") : qsTr("This character (%1)").arg(dlg.client.character); font.bold: true; opacity: 0.7 }
                        Repeater {
                            model: group.modelData
                            ColumnLayout {
                                id: row
                                required property int index
                                required property string text
                                required property bool editing
                                Layout.fillWidth: true
                                RowLayout {
                                    visible: !row.editing
                                    BBText {
                                        Layout.fillWidth: true
                                        Layout.alignment: Qt.AlignVCenter
                                        source: row.text
                                        renderer: dlg.client
                                    }
                                    IconButton { icon.name: "insert-text"; text: qsTr("Insert"); onClicked: dlg.insert(row.text) }
                                    IconButton { icon.name: "edit-copy"; text: qsTr("Copy"); onClicked: Clipboard.setText(row.text) }
                                    IconButton { icon.name: "document-edit"; text: qsTr("Edit"); onClicked: group.modelData.setProperty(row.index, "editing", true) }
                                    IconButton { icon.name: "edit-delete"; text: qsTr("Delete"); onClicked: dlg.remove(group.modelData, row.index) }
                                }
                                ColumnLayout {
                                    visible: row.editing
                                    onVisibleChanged: if (visible) draft.input.forceActiveFocus()
                                    BBEditor {
                                        id: draft
                                        client: dlg.client
                                        host: dlg.host
                                        snippets: false
                                        Layout.fillWidth: true
                                        minHeight: 80
                                        placeholderText: qsTr("BBCode")
                                        text: row.text
                                    }
                                    RowLayout {
                                        RadioButton { id: mine; text: qsTr("This character"); checked: group.modelData === own }
                                        RadioButton { text: qsTr("All characters"); checked: group.modelData === everyone }
                                        Item { Layout.fillWidth: true }
                                        PushButton {
                                            text: qsTr("Save")
                                            icon.name: "document-save"
                                            enabled: draft.text.trim() !== ""
                                            onClicked: dlg.commit(group.modelData, row.index, draft.text.trim(), !mine.checked)
                                        }
                                        PushButton {
                                            text: qsTr("Cancel")
                                            icon.name: "dialog-cancel"
                                            onClicked: {
                                                if (group.modelData.get(row.index).stored) { draft.text = row.text; group.modelData.setProperty(row.index, "editing", false) }
                                                else group.modelData.remove(row.index)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Label { visible: own.count + everyone.count === 0; text: qsTr("No snippets yet"); opacity: 0.7 }
            }
        }
        PushButton { text: qsTr("New Snippet"); icon.name: "list-add"; enabled: !dlg.hasNew(); onClicked: dlg.addNew("") }
    }
}
