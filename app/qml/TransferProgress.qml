import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

AppDialog {
    id: dlg
    objectName: "transfer"
    signal finished()
    property var status: ({})
    readonly property bool done: status.finished === true
    function run(plan) {
        status = {}
        Desktop.bringRun(plan)
        open()
        poll.restart()
    }

    windowSize: Qt.size(460, 200)
    width: Math.min(parent.width - 40, 460)
    title: qsTr("Bring over from F-Chat")
    closePolicy: Popup.NoAutoClose
    contentHeight: column.implicitHeight

    Timer {
        id: poll
        interval: 200
        repeat: true
        onTriggered: {
            dlg.status = JSON.parse(Desktop.bringStatus())
            if (dlg.done) stop()
        }
    }

    readonly property string stepText: ({
        "backup": qsTr("Backing up…"), "import": qsTr("Copying the logs into %1…").arg(Qt.application.displayName), "settings": qsTr("Bringing the settings over…"), "export": qsTr("Writing the logs in F-Chat's format…")
    })[status.step] ?? qsTr("Starting…")
    function left() {
        const { done, total, ms } = status
        if (!(total > 0) || !(done > 0) || ms < 3000) return ""
        const s = (total - done) * ms / done / 1000
        return s < 60 ? qsTr("less than a minute left") : qsTr("about %n minute(s) left", "", Math.round(s / 60))
    }

    ColumnLayout {
        id: column
        width: parent.width
        spacing: 8
        Label { visible: !dlg.done; Layout.fillWidth: true; font.bold: true; text: dlg.stepText }
        ProgressBar {
            visible: !dlg.done
            Layout.fillWidth: true
            indeterminate: !(dlg.status.total > 0) || dlg.status.step === "settings"
            value: dlg.status.total > 0 ? dlg.status.done / dlg.status.total : 0
        }
        Label {
            visible: !dlg.done
            Layout.fillWidth: true
            opacity: 0.7
            text: dlg.status.total > 0 && dlg.status.step !== "settings" ? [qsTr("%1 of %2").arg(Desktop.humanSize(dlg.status.done)).arg(Desktop.humanSize(dlg.status.total)), dlg.left()].filter(t => t).join(" · ") : ""
        }
        ScrollView {
            visible: dlg.done
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(notice.implicitHeight, Screen.desktopAvailableHeight * 0.6)
            contentWidth: availableWidth
            Label {
                id: notice
                width: parent.width
                wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                textFormat: Text.PlainText
                color: dlg.status.error ? Colors.negative : palette.windowText
                text: dlg.status.text ?? ""
            }
        }
    }

    footer: DialogButtons {
        PushButton { visible: dlg.done && dlg.status.folder !== ""; text: qsTr("Open folder"); icon.name: "folder-open"; DialogButtonBox.buttonRole: DialogButtonBox.ActionRole; onClicked: Qt.openUrlExternally(Desktop.fileUrl(dlg.status.folder)) }
        PushButton { visible: !dlg.done; text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.ActionRole; onClicked: Desktop.bringCancel() }
        PushButton { visible: dlg.done; text: qsTr("OK"); icon.name: "dialog-ok"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
    }
    // The window was sized for the progress bar: it grows to show the notice (not kept as the
    // user's size).
    onDoneChanged: if (done && separate) Qt.callLater(() => {
        dlg.height = Math.max(dlg.height, dlg.implicitHeight)
        dlg.settled = Qt.size(dlg.width, dlg.height)
    })
    onAccepted: finished()
}
