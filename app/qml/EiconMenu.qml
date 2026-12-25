import QtQuick
import QtQuick.Controls
import fcq

AppMenu {
    id: root
    required property var client
    property string name: ""
    property int level: 0
    property string collage: ""
    function show(name, collage) {
        root.name = name
        root.collage = collage ?? ""
        level = client.favoriteEicon(name)
        openAtPointer()
    }
    MenuItem { text: qsTr("Copy Eicon Name"); onTriggered: Clipboard.setText(root.name) }
    MenuItem { visible: root.collage !== ""; height: visible ? implicitHeight : 0; text: qsTr("Copy Collage"); onTriggered: Clipboard.setText(root.collage) }
    MenuSeparator { visible: root.client.character !== ""; height: visible ? implicitHeight : 0 }
    MenuItem {
        visible: root.client.character !== "" && root.level !== 1
        height: visible ? implicitHeight : 0
        text: qsTr("Favorite for %1").arg(root.client.character)
        onTriggered: root.client.setFavoriteEicon(root.name, 1)
    }
    MenuItem {
        visible: root.client.character !== "" && root.level !== 2
        height: visible ? implicitHeight : 0
        text: qsTr("Favorite for All Characters")
        onTriggered: root.client.setFavoriteEicon(root.name, 2)
    }
    MenuItem {
        visible: root.client.character !== "" && root.level !== 0
        height: visible ? implicitHeight : 0
        text: qsTr("Remove from Favorites")
        onTriggered: root.client.setFavoriteEicon(root.name, 0)
    }
}
