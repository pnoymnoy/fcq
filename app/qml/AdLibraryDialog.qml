import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "adlibrary"
    required property var host
    property int maxBytes: 50000

    function openNow() {
        ads.clear()
        for (const a of JSON.parse(client.ads() || "[]")) ads.append({ content: a.content, tagText: a.tags.join(", "), disabled: a.disabled })
        if (ads.count === 0) addAd()
        maxBytes = client.adMax()
        open()
    }
    function addAd() { ads.append({ content: "", tagText: "", disabled: false }) }
    function save() {
        const list = []
        for (let i = 0; i < ads.count; ++i) {
            const a = ads.get(i)
            list.push({ content: a.content, tags: a.tagText.split(/[,\s]+/).filter(t => t), disabled: a.disabled })
        }
        client.setAds(JSON.stringify(list))
    }

    ListModel { id: ads }

    fits: Qt.size(720, 700)
    title: qsTr("Ad Library")
    standardButtons: Dialog.Save | Dialog.Cancel
    onAccepted: save()
    footer: DialogButtons {
        PushButton {
            text: qsTr("Post Ads…")
            icon.name: "media-playback-start"
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            onClicked: { dlg.save(); dlg.close(); dlg.host.showPostAds("") }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        ScrollArea {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: list
                clip: true
                spacing: 14
                model: ads
                delegate: ColumnLayout {
                    id: entry
                    required property int index
                    required property string content
                    required property string tagText
                    required property bool disabled
                    width: ListView.view.width - 14
                    RowLayout {
                        Label { text: qsTr("Ad #%1").arg(entry.index + 1); font.bold: true; Layout.fillWidth: true }
                        IconButton { icon.name: "go-up"; text: qsTr("Move up"); enabled: entry.index > 0; onClicked: ads.move(entry.index, entry.index - 1, 1) }
                        IconButton { icon.name: "go-down"; text: qsTr("Move down"); enabled: entry.index < ads.count - 1; onClicked: ads.move(entry.index, entry.index + 1, 1) }
                        IconButton { icon.name: "edit-delete"; text: qsTr("Remove"); onClicked: ads.remove(entry.index) }
                    }
                    BBEditor {
                        id: body
                        client: dlg.client
                        host: dlg.host
                        enabled: !entry.disabled
                        Layout.fillWidth: true
                        minHeight: 70
                        placeholderText: qsTr("Ad text (BBCode)")
                        text: entry.content
                        onTextChanged: if (text !== entry.content) ads.setProperty(entry.index, "content", text)
                    }
                    RowLayout {
                        TextField {
                            Layout.fillWidth: true
                            enabled: !entry.disabled
                            placeholderText: qsTr("Tags, e.g. romance, sub, pony")
                            text: entry.tagText
                            onTextChanged: if (text !== entry.tagText) ads.setProperty(entry.index, "tagText", text)
                        }
                        CheckBox { text: qsTr("Disabled"); checked: entry.disabled; onToggled: ads.setProperty(entry.index, "disabled", checked) }
                        Label {
                            readonly property int used: dlg.host.utf8Length(body.text)
                            text: used + " / " + dlg.maxBytes
                            color: used > dlg.maxBytes ? Colors.negative : palette.text
                            opacity: 0.6
                            font.pointSize: Colors.basePt * 0.8
                        }
                    }
                }
            }
        }
        PushButton { text: qsTr("Add Ad"); icon.name: "list-add"; onClicked: { dlg.addAd(); list.positionViewAtEnd() } }
    }
}
