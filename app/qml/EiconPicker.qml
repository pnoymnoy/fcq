import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq.native

AppDialog {
    id: picker
    objectName: "eicons"
    property bool animate: true
    property var insert: null
    readonly property int tile: 72
    readonly property int gap: 6
    readonly property int columns: Math.max(1, Math.floor((list.width + gap) / (tile + gap)))
    property var favorites: []
    // One tooltip for all tiles (a tooltip each is a popup each).
    PlainToolTip {
        id: tileTip
        property Item owner: null
        parent: owner
        visible: owner !== null
        plainText: owner ? [owner.modelData, qsTr("%1 (%2's favorite)").arg(owner.modelData).arg(picker.client.character), qsTr("%1 (favorite of all characters)").arg(owner.modelData)][owner.favorite] : ""
    }
    property var recent: []
    property var results: []
    readonly property var rows: {
        const out = [], n = columns
        const group = (title, names) => {
            if (!names.length) return
            if (title) out.push({ title })
            for (let i = 0; i < names.length; i += n) out.push({ names: names.slice(i, i + n) })
        }
        const typing = search.text.trim() !== ""
        group(typing ? "" : qsTr("Favorites"), typing ? [] : favorites)
        group(typing ? "" : qsTr("Recent"), typing ? [] : recent)
        group(typing ? qsTr("Results") : qsTr("Random"), typing ? results : results.filter(n => !favorites.includes(n) && !recent.includes(n)))
        return out
    }
    title: qsTr("Eicons")
    standardButtons: Dialog.Close
    width: 640
    height: 600
    windowSize: Qt.size(640, 600)

    function openFor(insert) {
        picker.insert = insert
        search.text = ""
        client.refreshEicons(3600)
        update()
        debounce.stop()
        open()
        search.forceActiveFocus()
    }
    function update() {
        favorites = client.eiconFavorites()
        recent = client.recentEicons()
        results = client.eiconSearch(search.text)
        status.text = client.eiconStatus()
    }
    onClosed: { favorites = []; recent = []; results = [] }
    function pick(name, keepOpen) {
        insert(name)
        client.noteEicon(name)
        if (!keepOpen) close()
    }
    Connections {
        target: picker.client
        // The random page stays: a new one reshuffled every tile under the pointer.
        function onEiconsChanged() {
            if (!picker.opened) return
            picker.favorites = picker.client.eiconFavorites()
            picker.recent = picker.client.recentEicons()
            status.text = picker.client.eiconStatus()
            if (search.text.trim() !== "" || picker.results.length === 0) picker.results = picker.client.eiconSearch(search.text)
        }
    }
    EiconMenu { id: menu; client: picker.client }
    Timer { id: debounce; interval: 200; onTriggered: picker.update() }

    contentItem: ColumnLayout {
        RowLayout {
            TextField {
                id: search
                objectName: "eiconSearch"
                Layout.fillWidth: true
                placeholderText: qsTr("Search eicons")
                onTextChanged: debounce.restart()
                Keys.onReturnPressed: {
                    debounce.stop()
                    picker.update()
                    const first = picker.rows.find(r => r.names)?.names[0]    // the first eicon shown
                    if (first) picker.pick(first, false)
                }
            }
            IconButton {
                icon.name: "view-refresh"
                text: qsTr("Update the eicon list")
                onClicked: picker.client.refreshEicons(0)
            }
        }
        ScrollArea {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: list
                objectName: "eiconGrid"
                clip: true
                activeFocusOnTab: true
                property int curRow: 0
                property int curCol: 0
                readonly property var curNames: picker.rows[curRow]?.names ?? []
                function moveTile(dr, dc) {
                    let r = curRow, c = curCol + dc
                    const names = (i) => picker.rows[i]?.names
                    if (dc) {
                        if (c < 0) { do r-- ; while (r >= 0 && !names(r)); if (r < 0) return; c = names(r).length - 1 }
                        else if (c >= curNames.length) { do r++ ; while (r < picker.rows.length && !names(r)); if (r >= picker.rows.length) return; c = 0 }
                    } else {
                        do r += dr; while (r >= 0 && r < picker.rows.length && !names(r))
                        if (r < 0 || r >= picker.rows.length) return
                        c = Math.min(c, names(r).length - 1)
                    }
                    curRow = r; curCol = c
                    positionViewAtIndex(r, ListView.Contain)
                }
                function pickCurrent(keep) { const n = curNames[curCol]; if (n) picker.pick(n, keep) }
                onActiveFocusChanged: if (activeFocus && !curNames.length) { curRow = Math.max(0, picker.rows.findIndex(r => r.names)); curCol = 0 }
                Keys.onPressed: (event) => {
                    const k = event.key
                    if (k === Qt.Key_Left) moveTile(0, -1)
                    else if (k === Qt.Key_Right) moveTile(0, 1)
                    else if (k === Qt.Key_Up) moveTile(-1, 0)
                    else if (k === Qt.Key_Down) moveTile(1, 0)
                    else if ([Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space].includes(k)) pickCurrent((event.modifiers & Qt.ShiftModifier) !== 0)
                    else return
                    event.accepted = true
                }
                spacing: picker.gap
                model: picker.rows
                delegate: Item {
                    id: row
                    required property var modelData
                    required property int index
                    width: list.width
                    height: modelData.title ? heading.implicitHeight + 4 : picker.tile
                    Label {
                        id: heading
                        visible: !!row.modelData.title
                        text: row.modelData.title ?? ""
                        font.bold: true
                        opacity: 0.8
                        anchors.bottom: parent.bottom
                    }
                    Row {
                        spacing: picker.gap
                        Repeater {
                            model: row.modelData.names ?? []
                            delegate: Item {
                                id: cell
                                required property string modelData
                                required property int index
                                readonly property int favorite: picker.client.favoriteEicon(modelData)
                                width: picker.tile
                                height: picker.tile
                                Accessible.role: Accessible.Button
                                Accessible.name: modelData
                                Accessible.onPressAction: picker.pick(modelData, false)
                                Rectangle { anchors.fill: parent; visible: list.activeFocus && list.curRow === row.index && list.curCol === cell.index; color: "transparent"; border.color: palette.highlight; border.width: 2 }
                                EiconImage {
                                    anchors.fill: parent
                                    source: "https://static.f-list.net/images/eicon/" + encodeURIComponent(cell.modelData.toLowerCase()) + (picker.animate ? ".gif" : ".png")
                                }
                                Label { visible: cell.favorite > 0; text: cell.favorite === 1 ? "☆" : "★"; color: Colors.gold; anchors.right: parent.right; anchors.top: parent.top }
                                MouseArea {
                                    id: area
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    onClicked: (mouse) => mouse.button === Qt.RightButton ? menu.show(cell.modelData)
                                                                                         : picker.pick(cell.modelData, (mouse.modifiers & Qt.ShiftModifier) !== 0)
                                    onContainsMouseChanged: if (containsMouse) tileTip.owner = cell; else if (tileTip.owner === cell) tileTip.owner = null
                                }
                            }
                        }
                    }
                }
            }
        }
        RowLayout {
            Label { id: status; opacity: 0.7; Layout.fillWidth: true; elide: Text.ElideRight }
            Label {
                text: qsTr("List by <a href='https://xariah.net'>xariah.net</a>")
                textFormat: Text.StyledText
                opacity: 0.6
                onLinkActivated: (link) => Qt.openUrlExternally(link)
                HoverHandler { cursorShape: parent.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor }
            }
        }
    }
}
