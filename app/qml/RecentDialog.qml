import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

AppDialog {
    id: dlg
    objectName: "recent"
    required property var host
    property bool showAvatars: true
    property var recent: ({ private: [], channels: [] })

    function openNow() {
        recent = JSON.parse(client.recentConversations() || '{"private":[],"channels":[]}')
        open()
    }

    fits: Qt.size(500, 600)
    title: qsTr("Recent Conversations")
    standardButtons: Dialog.Close

    ColumnLayout {
        anchors.fill: parent
        TabBar {
            id: tabs
            Layout.fillWidth: true
            AppTabButton { text: qsTr("Private Messages (%1)").arg(dlg.recent.private.length) }
            AppTabButton { text: qsTr("Channels (%1)").arg(dlg.recent.channels.length) }
        }
        ScrollArea {
            Layout.fillWidth: true
            Layout.fillHeight: true
            GridView {
                id: grid
                clip: true
                readonly property int columns: Math.max(1, Math.floor(width / 200))
                cellWidth: width / columns
                cellHeight: 36
                model: tabs.currentIndex === 0 ? dlg.recent.private : dlg.recent.channels
                delegate: ItemDelegate {
                    id: entry
                    required property var modelData
                    readonly property bool pm: tabs.currentIndex === 0
                    width: grid.cellWidth
                    height: grid.cellHeight
                    onClicked: {
                        dlg.close()
                        if (pm) dlg.client.openPrivate(modelData.name); else dlg.client.openChannel(modelData.id)
                    }
                    TapHandler { enabled: entry.pm; acceptedButtons: Qt.RightButton; onTapped: dlg.host.userMenuFor(entry.modelData.name, "", entry) }
                    contentItem: RowLayout {
                        Avatar { visible: entry.pm && dlg.showAvatars; name: entry.modelData.name; size: 20; status: entry.modelData.status ?? "" }
                        StatusIcon {
                            visible: entry.pm && !dlg.showAvatars
                            status: entry.modelData.status ?? ""
                        }
                        Label {
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            text: entry.pm ? entry.modelData.name : "#" + entry.modelData.name
                            color: entry.pm ? Colors.gender(entry.modelData.gender) : palette.text
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }
    }
}
