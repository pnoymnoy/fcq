import fcq
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "postads"
    required property var host
    property var ads: []
    property var tags: []
    property var channels: []
    property var chosenTags: []
    property var chosenChannels: []
    property bool random: true
    property int minutes: 180
    readonly property var enabledAds: ads.filter(a => !a.disabled)
    property double now: Date.now()
    readonly property var postingIds: { const ids = []; for (let i = 0; i < postingNow.count; ++i) ids.push(postingNow.get(i).id); return ids }
    readonly property int matches: enabledAds.filter(a => a.tags.some(t => chosenTags.includes(t))).length

    function refresh() {
        const list = JSON.parse(client.adCampaigns() || "[]")
        now = Date.now()
        for (let i = postingNow.count - 1; i >= 0; --i)
            if (!list.some(c => c.id === postingNow.get(i).id)) postingNow.remove(i)
        for (const c of list) {
            let i = 0
            while (i < postingNow.count && postingNow.get(i).id !== c.id) ++i
            if (i < postingNow.count) postingNow.set(i, c)
            else postingNow.append(c)
        }
    }
    function act(key, action) { client.campaignAction(key, action); refresh() }
    function actAll(action) { for (let i = postingNow.count - 1; i >= 0; --i) client.campaignAction(postingNow.get(i).key, action); refresh() }
    ListModel { id: postingNow }
    readonly property alias postingModel: postingNow
    Timer { running: dlg.visible; interval: 1000; repeat: true; onTriggered: dlg.refresh() }

    /// `channel` (an id) starts out chosen ("" for none).
    function openFor(channel) {
        ads = JSON.parse(client.ads() || "[]")
        const seen = []
        for (const a of enabledAds) for (const t of a.tags) if (!seen.includes(t)) seen.push(t)
        tags = seen
        channels = JSON.parse(client.adChannels() || "[]")
        chosenTags = tags.length === 1 ? tags : []
        chosenChannels = channel && channels.some(c => c.id === channel) ? [channel] : []
        refresh()
        open()
    }

    fits: Qt.size(520, 620)
    title: qsTr("Post Ads")
    standardButtons: Dialog.Cancel
    onAccepted: client.startAds(JSON.stringify({ tags: chosenTags, channels: chosenChannels, random: random, minutes: minutes }))
    footer: DialogButtons {
        PushButton {
            text: qsTr("Ad Library…")
            icon.source: Desktop.ownIcon("rectangle-ad", String(palette.buttonText))
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: { dlg.close(); dlg.host.showAdLibrary() }
        }
        PushButton {
            visible: dlg.enabledAds.length > 0
            text: qsTr("Start Posting")
            icon.name: "media-playback-start"
            enabled: dlg.matches > 0 && dlg.chosenChannels.length > 0
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }

    ColumnLayout {
        anchors.fill: parent
        ColumnLayout {
            visible: dlg.enabledAds.length === 0
            Label { text: qsTr("No ads to post yet."); font.bold: true }
            Label { text: qsTr("Write some in the ad library first, then come back here to post them."); wrapMode: Text.Wrap; Layout.fillWidth: true }
            PushButton { text: qsTr("Open Ad Library"); icon.source: Desktop.ownIcon("rectangle-ad", String(palette.buttonText)); onClicked: { dlg.close(); dlg.host.showAdLibrary() } }
        }
        ScrollArea {
            visible: dlg.enabledAds.length > 0 || postingNow.count > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                ColumnLayout {
                    visible: postingNow.count > 0
                    Layout.fillWidth: true
                    RowLayout {
                        Label { text: qsTr("Posting now"); font.bold: true; Layout.fillWidth: true }
                        IconButton { display: AbstractButton.TextBesideIcon; objectName: "renewall"; text: qsTr("Renew All"); icon.name: "view-refresh"; onClicked: dlg.actAll("renew") }
                        IconButton { display: AbstractButton.TextBesideIcon; objectName: "stopall"; text: qsTr("Stop All"); icon.name: "media-playback-stop"; onClicked: dlg.actAll("stop") }
                    }
                    Repeater {
                        model: postingNow
                        delegate: ColumnLayout {
                            id: row
                            required property string key
                            required property string name
                            required property double next
                            required property double expires
                            required property bool started
                            required property string coming
                            Layout.fillWidth: true
                            spacing: 0
                            RowLayout {
                                Label { text: "#" + row.name; textFormat: Text.PlainText; font.bold: true }
                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    text: (row.started ? qsTr("next in %1 · stops in %2") : qsTr("first in %1 · stops in %2")).arg(Colors.span(row.next - dlg.now)).arg(Colors.span(row.expires - dlg.now))
                                }
                                IconButton { text: qsTr("Skip"); icon.name: "media-skip-forward"; onClicked: dlg.act(row.key, "skip") }
                                IconButton { objectName: "rowrenew"; text: qsTr("Renew"); icon.name: "view-refresh"; onClicked: dlg.act(row.key, "renew") }
                                IconButton { objectName: "rowstop"; text: qsTr("Stop"); icon.name: "media-playback-stop"; onClicked: dlg.act(row.key, "stop") }
                            }
                            Label { Layout.fillWidth: true; textFormat: Text.PlainText; elide: Text.ElideRight; opacity: 0.8; text: row.coming }
                        }
                    }
                    MenuSeparator { Layout.fillWidth: true }
                }
                ColumnLayout {
                    visible: dlg.enabledAds.length > 0
                    Layout.fillWidth: true
                    Label { text: qsTr("Tags"); font.bold: true }
                    Label { text: qsTr("Post the ads with any of these tags:"); opacity: 0.8 }
                    Flow {
                        Layout.fillWidth: true
                        Repeater {
                            model: dlg.tags
                            delegate: CheckBox {
                                required property string modelData
                                text: modelData
                                checked: dlg.chosenTags.includes(modelData)
                                onClicked: dlg.chosenTags = Colors.toggle(dlg.chosenTags, modelData)
                            }
                        }
                    }
                    Label { text: qsTr("Channels"); font.bold: true; Layout.topMargin: 8 }
                    Label { visible: dlg.channels.length === 0; text: qsTr("None of your open channels allow ads."); wrapMode: Text.Wrap; Layout.fillWidth: true; opacity: 0.8 }
                    Repeater {
                        model: dlg.channels
                        delegate: CheckBox {
                            objectName: "channelbox"
                            required property var modelData
                            checked: dlg.chosenChannels.includes(modelData.id)
                            onClicked: dlg.chosenChannels = Colors.toggle(dlg.chosenChannels, modelData.id)
                            Component.onCompleted: {
                                contentItem.textFormat = Text.PlainText
                                text = Qt.binding(() => dlg.postingIds.includes(modelData.id) ? qsTr("#%1 (posting)").arg(modelData.name) : "#" + modelData.name)
                            }
                        }
                    }
                    Label { text: qsTr("Order"); font.bold: true; Layout.topMargin: 8 }
                    RadioButton { text: qsTr("Random"); checked: dlg.random; onClicked: dlg.random = true }
                    RadioButton { text: qsTr("As in the ad library"); checked: !dlg.random; onClicked: dlg.random = false }
                    RowLayout {
                        Layout.topMargin: 8
                        Label { text: qsTr("Post for"); font.bold: true }
                        KeyComboBox {
                            textRole: "text"
                            valueRole: "value"
                            model: [{ value: 30, text: qsTr("30 minutes") }, { value: 60, text: qsTr("1 hour") }, { value: 120, text: qsTr("2 hours") }, { value: 180, text: qsTr("3 hours") }]
                            currentIndex: Math.max(0, indexOfValue(dlg.minutes))
                            onActivated: dlg.minutes = currentValue
                        }
                    }
                }
            }
        }
        Label { visible: dlg.enabledAds.length > 0; text: qsTr("%n ad(s) will be used.", "", dlg.matches); Layout.fillWidth: true }
    }
}
