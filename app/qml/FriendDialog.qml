import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Dialog {
    id: dlg
    // The window's palette as it is now (see AppMenu).
    palette: ApplicationWindow.window?.palette ?? undefined
    required property var client
    property string target: ""
    property var list: null
    property string error: ""
    property int request: 0

    function openFor(name) {
        target = name
        list = null
        existing.clear()
        pending.clear()
        incoming.clear()
        error = ""
        client.profilePart(name, "friendlist", 0, ++request)
        open()
    }
    function act(action, a, b) { error = ""; client.friendAction(target, action, String(a), String(b ?? ""), ++request) }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(480, parent.width - 20)
    modal: true
    focus: true
    title: qsTr("Friends: %1").arg(target)
    standardButtons: Dialog.Close

    Connections {
        target: dlg.client
        function onProfilePartLoaded(n, part, json) {
            if (part !== "friendlist" || n.toLowerCase() !== dlg.target.toLowerCase()) return
            const v = JSON.parse(json)
            if (v.id !== dlg.request) return
            if (v.error) dlg.error = v.error
            else { dlg.list = v; dlg.fill(existing, v.existing); dlg.fill(pending, v.pending); dlg.fill(incoming, v.incoming) }
        }
    }

    ListModel { id: existing }
    ListModel { id: pending }
    ListModel { id: incoming }
    function fill(model, items) {
        const rows = (items ?? []).map(e => ({ eid: e.id, sourceId: e.source?.id ?? 0, sourceName: e.source?.name ?? "", targetId: e.target?.id ?? 0, targetName: e.target?.name ?? "", createdAt: e.createdAt ?? 0 }))
        for (let i = model.count - 1; i >= 0; i--)
            if (!rows.some(r => r.eid === model.get(i).eid)) model.remove(i)
        rows.forEach((r, i) => { if (i >= model.count || model.get(i).eid !== r.eid) model.insert(i, r) })
        while (model.count > rows.length) model.remove(model.count - 1)
    }

    component Entry: RowLayout {
        property string who
        property string when
        Layout.fillWidth: true
        Avatar { name: parent.who; size: 28 }
        Label { textFormat: Text.PlainText; text: parent.who; Layout.fillWidth: true; elide: Text.ElideRight }
        Label { text: parent.when; opacity: 0.6 }
    }
    function since(t) { return t ? Colors.date(t) : "" }

    contentHeight: column.implicitHeight
    ColumnLayout {
        id: column
        width: parent.width
        Label { visible: !dlg.list && !dlg.error; text: qsTr("Loading…") }
        Label { visible: dlg.error !== ""; text: dlg.error; textFormat: Text.PlainText; color: Colors.negative; wrapMode: Text.Wrap; Layout.fillWidth: true }

        Label { visible: existing.count > 0; text: qsTr("Friends with"); font.bold: true }
        Repeater {
            model: existing
            Entry {
                required property int sourceId
                required property int targetId
                required property string sourceName
                required property var createdAt
                who: sourceName
                when: qsTr("since %1").arg(dlg.since(createdAt))
                PushButton { text: qsTr("Remove"); icon.name: "list-remove-user"; onClicked: dlg.act("remove", sourceId, targetId) }
            }
        }
        Label { visible: pending.count > 0; text: qsTr("Requests you sent"); font.bold: true }
        Repeater {
            model: pending
            Entry {
                required property int eid
                required property string sourceName
                required property var createdAt
                who: sourceName
                when: dlg.since(createdAt)
                PushButton { text: qsTr("Cancel"); icon.name: "dialog-cancel"; onClicked: dlg.act("cancel", eid) }
            }
        }
        Label { visible: incoming.count > 0; text: qsTr("Requests to you"); font.bold: true }
        Repeater {
            model: incoming
            Entry {
                required property int eid
                required property string targetName
                required property var createdAt
                who: targetName
                when: dlg.since(createdAt)
                PushButton { text: qsTr("Accept"); icon.name: "dialog-ok-apply"; onClicked: dlg.act("accept", eid) }
                PushButton { text: qsTr("Ignore"); icon.name: "list-remove"; onClicked: dlg.act("deny", eid) }
            }
        }
        RowLayout {
            visible: dlg.list !== null
            Layout.topMargin: 8
            Label { text: qsTr("Send a request from") }
            KeyComboBox { id: from; model: Array.from(dlg.client.characters); currentIndex: Math.max(0, model.indexOf(dlg.client.character)); Layout.fillWidth: true }
            PushButton { text: qsTr("Request"); icon.name: "list-add-user"; onClicked: dlg.act("request", from.currentText) }
        }
    }
}
