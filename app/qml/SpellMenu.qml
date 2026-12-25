import QtQuick
import QtQuick.Controls
import fcq.native

Item {
    id: root
    property var target: null
    property var format: null
    Spell { id: spell }

    MouseArea {
        parent: root.target
        anchors.fill: parent
        acceptedButtons: Qt.RightButton
        cursorShape: Qt.IBeamCursor
        onPressed: (mouse) => {
            const at = root.format.misspelling(root.target.positionAt(mouse.x, mouse.y))
            mouse.accepted = at.word !== undefined
            if (!mouse.accepted) return
            spellMenu.at = at
            spellMenu.fixes = spell.suggestions(at.word)
            spellMenu.openAtPointer()
        }
    }
    AppMenu {
        id: spellMenu
        property var at: ({})
        property var fixes: []
        Instantiator {
            model: spellMenu.fixes
            delegate: MenuItem {
                required property string modelData
                text: modelData
                onTriggered: root.format.replace(spellMenu.at.start, spellMenu.at.end, modelData)
            }
            onObjectAdded: (i, item) => spellMenu.insertItem(i, item)
            onObjectRemoved: (i, item) => spellMenu.removeItem(item)
        }
        MenuSeparator {}
        MenuItem { text: qsTr("Add “%1” to Dictionary").arg(spellMenu.at.word); onTriggered: { spell.add(spellMenu.at.word); root.format.refresh() } }
        MenuItem { text: qsTr("Ignore “%1”").arg(spellMenu.at.word); onTriggered: { spell.ignore(spellMenu.at.word); root.format.refresh() } }
    }
}
