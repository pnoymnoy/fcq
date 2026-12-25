import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

QtObject {
    component Bar: TabBar {
        required property var dialog
        Layout.fillWidth: true
        currentIndex: dialog.scope
        onCurrentIndexChanged: dialog.scope = currentIndex
        AppTabButton { text: qsTr("All Characters") }
        AppTabButton { text: dialog.client.character }
    }
    component Note: Label {
        required property var dialog
        visible: dialog.mine
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.7
        textFormat: Text.PlainText
        text: qsTr("Settings in bold are %1's. The undo button next to a setting gives %1 the global setting again.").arg(dialog.client.character)
    }
    component Overridden: Label {
        required property var dialog
        property string value
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.7
        textFormat: Text.PlainText
        text: qsTr("Overridden for %1: %2").arg(dialog.client.character).arg(value)
    }
    component Undo: IconButton {
        icon.name: "edit-undo"
        text: qsTr("Use the setting for all characters")
    }
}
