import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: page
    required property var client
    property var taken: []
    signal logsRequested()
    signal settingsRequested()
    readonly property bool showAvatars: client.settings.show_avatars !== false
    readonly property var names: {
        const all = Array.from(client.characters)
        const recent = (client.globalSettings.recent_characters ?? []).filter(n => all.includes(n))
        return recent.concat(all.filter(n => !recent.includes(n))).filter(n => !taken.includes(n))
    }
    readonly property bool anyRecent: (client.globalSettings.recent_characters ?? []).some(n => names.includes(n))
    property string chosen
    function pick() {
        const i = names.indexOf(chosen)
        list.currentIndex = i >= 0 ? i : anyRecent ? 0 : Math.max(0, names.indexOf(client.defaultCharacter))
    }
    onNamesChanged: pick()
    Component.onCompleted: pick()
    onVisibleChanged: if (visible) list.forceActiveFocus()
    // A closing Log Out prompt hands focus back to the hidden chat's input.
    Connections {
        target: page.Window.window
        function onActiveFocusItemChanged() { if (page.visible && !page.Window.window.activeFocusItem?.visible) Qt.callLater(list.forceActiveFocus) }
    }
    function connect() { if (list.currentIndex >= 0) client.connectAs(names[list.currentIndex]) }
    readonly property int columns: Math.max(1, Math.min(names.length, 3, Math.floor((width - 80) / 220)))
    FontMetrics { id: fontMetrics }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.max(320, page.columns * 220 + 2)
        height: Math.min(implicitHeight, parent.height - 40)
        spacing: 8
        Label { text: qsTr("Choose a character"); font.pointSize: Colors.basePt * 1.6; Layout.alignment: Qt.AlignHCenter }
        GridView {
            id: list
            objectName: "characterList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: contentHeight + 2
            clip: true
            focus: true
            model: page.names
            onCurrentIndexChanged: page.chosen = page.names[currentIndex] ?? ""
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            cellWidth: Math.floor((width - 2) / page.columns)
            cellHeight: (page.showAvatars ? 32 : fontMetrics.height) + 12
            Rectangle { anchors.fill: parent; z: -1; color: palette.base; border.color: palette.mid }
            delegate: ItemDelegate {
                required property string modelData
                required property int index
                Accessible.name: modelData
                width: GridView.view.cellWidth
                height: GridView.view.cellHeight
                highlighted: GridView.isCurrentItem
                onClicked: list.currentIndex = index
                onDoubleClicked: { list.currentIndex = index; page.connect() }
                contentItem: RowLayout {
                    spacing: 8
                    Avatar { name: modelData; size: 32; visible: page.showAvatars }
                    Label { text: modelData; textFormat: Text.PlainText; elide: Text.ElideRight; Layout.fillWidth: true; color: highlighted ? palette.highlightedText : palette.text }
                }
            }
            Keys.onReturnPressed: page.connect()
            Keys.onEnterPressed: page.connect()
            property string typed: ""
            Timer { id: typedTimer; interval: 1000; onTriggered: list.typed = "" }
            Keys.onPressed: (event) => {
                if (!event.text || event.text < " " || event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) return
                typed += event.text.toLowerCase()
                typedTimer.restart()
                const i = page.names.findIndex(n => n.toLowerCase().startsWith(typed))
                if (i >= 0) currentIndex = i
                event.accepted = true
            }
        }
        PushButton {
            Layout.preferredWidth: 320
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Connect")
            icon.name: "network-connect"
            enabled: page.names.length > 0
            onClicked: page.connect()
        }
        Label { textFormat: Text.PlainText; text: client.error; color: Colors.negative; wrapMode: Text.Wrap; Layout.maximumWidth: 320; Layout.alignment: Qt.AlignHCenter; visible: text }
        PushButton { text: qsTr("Change Account"); icon.name: "system-switch-user"; flat: true; Layout.alignment: Qt.AlignHCenter; onClicked: client.backToLogin() }
        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            PushButton { text: qsTr("Browse Logs"); icon.name: "view-history"; flat: true; onClicked: logsRequested() }
            PushButton { objectName: "settingsButton"; text: qsTr("Settings…"); icon.name: "configure"; flat: true; onClicked: settingsRequested() }
        }
    }
}
