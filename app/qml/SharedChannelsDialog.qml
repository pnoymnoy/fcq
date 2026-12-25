import QtQuick
import QtQuick.Controls

AppDialog {
    id: dlg
    objectName: "sharedchannels"
    windowSize: Qt.size(360, 400)
    property string target: ""
    property var channels: []

    function openFor(name) {
        target = name
        channels = JSON.parse(client.sharedChannels(name) || "[]")
        open()
    }

    fits: Qt.size(360, 0)
    contentHeight: channels.length === 0 ? none.implicitHeight : Math.min(list.contentHeight, (parent ? parent.height : 700) - 200)
    title: qsTr("Channels for %1").arg(target)
    standardButtons: Dialog.Close

    Label {
        id: none
        visible: dlg.channels.length === 0
        textFormat: Text.PlainText
        text: qsTr("%1 isn't in any of your channels.").arg(dlg.target)
        opacity: 0.7
    }
    ScrollArea {
        anchors.fill: parent
        ListView {
            id: list
            clip: true
            model: dlg.channels
            delegate: ItemDelegate {
                required property var modelData
                width: ListView.view.width
                Accessible.name: contentItem.text
                contentItem: Label { text: "#" + modelData.name; textFormat: Text.PlainText; wrapMode: Text.Wrap }
                onClicked: { dlg.close(); dlg.client.select(modelData.key) }
            }
        }
    }
}
