import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "status"
    required property var host
    property var history: []
    readonly property int used: host.utf8Length(message.text)

    property alias messageBox: message
    function openNow() {
        choice.currentIndex = Math.max(0, choice.indexOfValue(client.ownStatus))
        timer.currentIndex = client.ownStatusResetAt > 0 ? timer.indexOfValue(-1) : timer.indexOfValue(0)
        message.text = client.ownStatusMessage
        history = client.statusHistory()
        open()
        message.input.forceActiveFocus()
        message.input.cursorPosition = message.text.length
    }

    fits: Qt.size(600, 0)
    title: qsTr("Set Status")
    standardButtons: Dialog.Ok | Dialog.Cancel
    Component.onCompleted: standardButton(Dialog.Ok).enabled = Qt.binding(() => dlg.used <= 255)
    onAccepted: client.setStatus(choice.currentValue, message.text, timer.currentValue)

    contentHeight: column.implicitHeight
    ColumnLayout {
        id: column
        anchors.fill: parent
        RowLayout {
            StatusIcon { status: choice.currentValue ?? "" }
            KeyComboBox {
                id: choice
                textRole: "text"
                valueRole: "value"
                model: Colors.statuses.filter(s => s.settable).map(s => ({ value: s.name, text: Colors.statusLabel(s.name) }))
                implicitContentWidthPolicy: ComboBox.WidestText
                Layout.preferredWidth: implicitContentWidth + leftPadding + rightPadding + implicitHeight // + the arrow
                delegate: ItemDelegate {
                    required property var modelData
                    required property int index
                    width: choice.width
                    text: modelData.text
                    icon.source: Colors.statusIcon(modelData.value)
                    icon.color: "transparent"
                    highlighted: choice.highlightedIndex === index
                }
            }
        }
        RowLayout {
            Label { text: qsTr("Reset after") }
            KeyComboBox {
                id: timer
                textRole: "text"
                valueRole: "value"
                model: (client.ownStatusResetAt > 0 ? [{ value: -1, text: qsTr("Keep the current timer") }] : []).concat([
                        { value: 0, text: qsTr("Don't reset") }, { value: 30, text: qsTr("30 minutes") }, { value: 60, text: qsTr("1 hour") },
                        { value: 120, text: qsTr("2 hours") }, { value: 240, text: qsTr("4 hours") }, { value: 480, text: qsTr("8 hours") }])
            }
            Label {
                visible: client.ownStatusResetAt > 0
                opacity: 0.7
                text: qsTr("Resets in %1").arg(Colors.span(client.ownStatusResetAt - clock.now))
                Timer { id: clock; property double now: Date.now(); running: dlg.visible; interval: 1000; repeat: true; onTriggered: now = Date.now() }
            }
        }
        BBEditor {
            id: message
            client: dlg.client
            host: dlg.host
            Layout.fillWidth: true
            placeholderText: qsTr("Status message")
        }
        Label {
            Layout.alignment: Qt.AlignRight
            text: dlg.used + " / 255"
            color: dlg.used > 255 ? Colors.negative : palette.text
            opacity: 0.6
            font.pointSize: Colors.basePt * 0.8
        }
        Label { visible: dlg.history.length > 0; text: qsTr("Recent"); font.bold: true; opacity: 0.7 }
        ListView {
            id: recent
            visible: dlg.history.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 200)
            Layout.fillHeight: true
            clip: true
            ScrollBar.vertical: ScrollBar { policy: recent.contentHeight > recent.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }
            model: dlg.history
            currentIndex: -1
            activeFocusOnTab: true
            keyNavigationEnabled: true
            highlightMoveDuration: 0
            highlight: Rectangle { color: palette.highlight; opacity: 0.25; radius: 3 }
            function take() {
                if (currentIndex < 0) return
                message.text = dlg.history[currentIndex]
                message.input.forceActiveFocus()
            }
            Keys.onReturnPressed: take()
            Keys.onEnterPressed: take()
            delegate: ItemDelegate {
                id: row
                required property string modelData
                required property int index
                width: ListView.view.width
                highlighted: false
                background: null
                onHoveredChanged: if (hovered) recent.currentIndex = index
                onClicked: { recent.currentIndex = index; recent.take() }
                contentItem: BBText {
                    enabled: false
                    color: row.palette.text    // not the disabled grey
                    source: row.modelData
                    renderer: dlg.client
                    host: dlg.host
                }
            }
        }
    }
}
