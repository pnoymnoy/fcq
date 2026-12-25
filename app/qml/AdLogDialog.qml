import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "adlog"
    windowSize: Qt.size(700, 600)
    required property var host
    property string target: ""
    property var ads: []

    function openFor(name) {
        target = name
        ads = JSON.parse(client.adLog(name) || "[]")
        open()
    }

    fits: Qt.size(700, 0)
    contentHeight: dlg.ads.length === 0 ? none.implicitHeight : Math.min(list.contentHeight, (parent ? parent.height : 700) - 200)
    title: qsTr("Ads by %1").arg(target)
    standardButtons: Dialog.Close

    Label {
        id: none
        visible: dlg.ads.length === 0
        textFormat: Text.PlainText
        text: qsTr("%1 hasn't posted any ads you've seen in this session.").arg(dlg.target)
        opacity: 0.7
    }
    ScrollArea {
        anchors.fill: parent
        ListView {
            id: list
            clip: true
            spacing: 12
            model: dlg.ads
            delegate: ColumnLayout {
                required property var modelData
                width: ListView.view.width - 12
                spacing: 2
                Label { textFormat: Text.PlainText; text: "#" + modelData.channel + " · " + Colors.time(modelData.time, false); font.bold: true }
                BBText {
                    Layout.fillWidth: true
                    html: modelData.html
                    overlays: modelData.overlays
                    source: modelData.raw
                    renderer: dlg.client
                    host: dlg.host
                }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: palette.mid }
            }
        }
    }
}
