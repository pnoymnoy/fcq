import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "channels"
    required property var channels
    required property var conversations
    title: qsTr("Channels")
    implicitWidth: 460
    implicitHeight: 520
    standardButtons: Dialog.Close
    function leave(id, name) {
        const key = "#" + id
        for (let i = 0; i < conversations.count; ++i)
            if (conversations.get(i, "key") === key && conversations.get(i, "pinned")) return confirmLeave.openFor(id, name)
        client.close(key)
    }

    ColumnLayout {
        anchors.fill: parent
        RowLayout {
            TextField { id: filter; placeholderText: qsTr("Filter"); Layout.fillWidth: true; onTextChanged: dlg.client.setChannelFilter(text, rooms.checked) }
            CheckBox { id: rooms; text: qsTr("Private rooms"); onToggled: dlg.client.setChannelFilter(filter.text, checked) }
        }
        ScrollArea {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: list
                clip: true
                model: dlg.channels
                delegate: ItemDelegate {
                    id: item
                    required property string id
                    required property string name
                    required property int members
                    required property bool joined
                    width: ListView.view.width
                    onClicked: joined ? dlg.client.openChannel(id) : dlg.client.join(id)
                    contentItem: RowLayout {
                        // The state arrives from the server, so the box goes back to following it
                        // after acting.
                        CheckBox {
                            checked: item.joined
                            focusPolicy: Qt.NoFocus
                            padding: 0
                            onToggled: {
                                if (item.joined) dlg.leave(item.id, item.name); else dlg.client.join(item.id)
                                checked = Qt.binding(() => item.joined)
                            }
                        }
                        Label { textFormat: Text.PlainText; text: item.name; Layout.fillWidth: true; elide: Text.ElideRight; font.bold: item.joined }
                        Label { text: item.members; opacity: 0.6 }
                    }
                }
            }
        }
        RowLayout {
            TextField { id: newRoom; placeholderText: qsTr("New private room name"); Layout.fillWidth: true }
            PushButton { text: qsTr("Create"); icon.name: "list-add"; enabled: newRoom.text && dlg.client.phase === "connected"; onClicked: { dlg.client.send("_", "/makeroom " + newRoom.text, false); newRoom.text = "" } }
        }
    }

    Dialog {
        id: confirmLeave
        palette: ApplicationWindow.window?.palette ?? undefined
        property string channel: ""
        property string name: ""
        function openFor(id, name) { channel = id; confirmLeave.name = name; open() }
        anchors.centerIn: parent
        modal: true
        title: qsTr("Leave Channel")
        standardButtons: Dialog.Cancel
        footer: DialogButtons {
            PushButton { text: qsTr("Leave"); icon.name: "dialog-ok-apply"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
        }
        onAccepted: dlg.client.close("#" + channel)
        Label { text: qsTr("Leave the pinned channel %1?").arg(confirmLeave.name); textFormat: Text.PlainText }
    }
}
