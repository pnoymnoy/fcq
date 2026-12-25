import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "search"
    required property var host
    property var options: null
    property string error: ""
    /// null while the form shows.
    property var results: null
    property bool searching: false
    /// Answers still to come, and how many of them (the oldest) belong to searches the dialog was
    /// reopened on: FKS has no id to echo, the server answers in order.
    property int waiting: 0
    property int stale: 0
    property var kinks: []
    property var picked: ({})
    property string kinkFilter: ""
    property var history: []

    function answered() {
        waiting = Math.max(0, waiting - 1)
        if (stale > 0) { stale--; return false }
        return true
    }
    function openNow() {
        stale = waiting
        searching = false
        results = null
        error = ""
        if (!options) client.loadSearch()
        open()
    }
    function togglePick(field, value) {
        const p = Object.assign({}, picked)
        p[field] = Colors.toggle(p[field] || [], value)
        picked = p
    }
    function query() {
        const q = { kinks: kinks }
        for (const f in picked) if (picked[f].length) q[f] = picked[f]
        return q
    }
    function load(q) {
        kinks = q.kinks || []
        const p = {}
        for (const l of options.lists) p[l.field] = q[l.field] || []
        picked = p
    }
    function kinkName(id) { const k = options ? options.kinks.find(k => k.id === id) : null; return k ? k.name : qsTr("kink %1").arg(id) }
    function submit() {
        error = ""
        searching = true
        waiting++
        client.search(JSON.stringify(query()))
    }

    Connections {
        target: dlg.client
        function onPhaseChanged() { dlg.searching = false; dlg.waiting = dlg.stale = 0 }
        function onSearchReady(json) {
            const o = JSON.parse(json)
            if (o.error) dlg.error = o.error; else dlg.options = o
        }
        function onSearchResults(json) { if (dlg.answered()) { dlg.searching = false; dlg.results = JSON.parse(json) } }
        function onSearchFailed(error) { if (dlg.answered()) { dlg.searching = false; dlg.error = error } }
    }

    fits: Qt.size(640, 680)
    title: results ? qsTr("Results (%1)").arg(results.length) : qsTr("Search Characters")
    standardButtons: Dialog.Close
    footer: DialogButtons {
        PushButton { visible: !dlg.results; text: qsTr("Search"); icon.name: "edit-find"; enabled: !!dlg.options && !dlg.searching; DialogButtonBox.buttonRole: DialogButtonBox.ApplyRole; onClicked: dlg.submit() }
        PushButton { visible: !!dlg.results; text: qsTr("Start Another Search"); icon.name: "edit-clear"; DialogButtonBox.buttonRole: DialogButtonBox.ResetRole; onClicked: { dlg.results = null; dlg.error = "" } }
    }

    ColumnLayout {
        anchors.fill: parent
        Label { visible: dlg.error !== ""; text: dlg.error; color: Colors.negative; wrapMode: Text.Wrap; Layout.fillWidth: true; textFormat: Text.PlainText }
        BusyIndicator { visible: !dlg.options && dlg.error === ""; running: visible; Layout.alignment: Qt.AlignHCenter }

        ScrollArea {
            visible: !dlg.results && !!dlg.options
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                Label { text: qsTr("Kinks (Up to 5)"); font.bold: true }
                Flow {
                    Layout.fillWidth: true
                    spacing: 4
                    Repeater {
                        model: dlg.kinks
                        delegate: PushButton {
                            required property int modelData
                            text: dlg.kinkName(modelData) + "  ✕"
                            flat: true
                            onClicked: dlg.kinks = Colors.toggle(dlg.kinks, modelData)
                        }
                    }
                }
                TextField { placeholderText: qsTr("Filter kinks"); Layout.fillWidth: true; onTextChanged: dlg.kinkFilter = text.toLowerCase() }
                ScrollArea {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 150
                    ListView {
                        clip: true
                        model: dlg.options ? dlg.options.kinks.filter(k => k.name.toLowerCase().includes(dlg.kinkFilter)) : []
                        delegate: CheckDelegate {
                            required property var modelData
                            width: ListView.view.width
                            text: modelData.name
                            checked: dlg.kinks.includes(modelData.id)
                            enabled: checked || dlg.kinks.length < 5
                            onClicked: dlg.kinks = Colors.toggle(dlg.kinks, modelData.id)
                        }
                    }
                }
                Repeater {
                    model: dlg.options ? dlg.options.lists : []
                    delegate: ColumnLayout {
                        id: list
                        required property var modelData
                        visible: modelData.values.length > 0
                        Layout.fillWidth: true
                        Label { text: list.modelData.label; font.bold: true; Layout.topMargin: 6 }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 2
                            Repeater {
                                model: list.modelData.values
                                delegate: CheckBox {
                                    required property string modelData
                                    text: modelData
                                    checked: (dlg.picked[list.modelData.field] || []).includes(modelData)
                                    onClicked: dlg.togglePick(list.modelData.field, modelData)
                                }
                            }
                        }
                    }
                }
            }
        }

        ScrollArea {
            visible: !!dlg.results
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                clip: true
                spacing: 2
                model: dlg.results || []
                delegate: ItemDelegate {
                    id: hit
                    required property var modelData
                    readonly property bool looking: modelData.status === "looking"
                    width: ListView.view.width
                    onClicked: dlg.host.openProfile(modelData.name)
                    onHoveredChanged: dlg.client.hoverName(hovered ? modelData.name : "")
                    TapHandler { acceptedButtons: Qt.RightButton; onTapped: dlg.host.userMenuFor(hit.modelData.name, "", hit) }
                    contentItem: RowLayout {
                        spacing: 8
                        Avatar { visible: hit.looking && dlg.host.showAvatars; name: hit.modelData.name; size: 40; Layout.alignment: Qt.AlignTop }
                        StatusIcon { visible: !hit.looking || !dlg.host.showAvatars; status: hit.modelData.status }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            RowLayout {
                                Label { textFormat: Text.PlainText; text: hit.modelData.name; font.bold: true; color: hit.modelData.nameColor || palette.text }
                                Label { text: "·  " + Colors.statusLabel(hit.modelData.status) }
                            }
                            BBText {
                                visible: hit.modelData.html !== ""
                                Layout.fillWidth: true
                                html: hit.modelData.html
                                overlays: hit.modelData.overlays
                                source: hit.modelData.raw
                                renderer: dlg.client
                                host: dlg.host
                                opacity: 0.85
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            PushButton {
                visible: !dlg.results
                text: qsTr("History")
                icon.name: "view-history"
                enabled: !!dlg.options
                onClicked: { dlg.history = JSON.parse(dlg.client.searchHistory() || "[]"); historyMenu.openAtPointer() }
                AppMenu {
                    id: historyMenu
                    width: Math.min(implicitWidth, dlg.width - 40)
                    MenuItem { text: qsTr("No searches yet."); enabled: false; visible: dlg.history.length === 0; height: visible ? implicitHeight : 0 }
                    Instantiator {
                        model: dlg.history
                        delegate: MenuItem {
                            required property var modelData
                            text: modelData.label
                            onTriggered: dlg.load(modelData.query)
                        }
                        onObjectAdded: (i, item) => historyMenu.insertItem(i, item)
                        onObjectRemoved: (i, item) => historyMenu.removeItem(item)
                    }
                }
            }
            Item { Layout.fillWidth: true }
            BusyIndicator { visible: dlg.searching; running: visible; Layout.preferredHeight: 28; Layout.preferredWidth: 28 }
        }
    }
}
