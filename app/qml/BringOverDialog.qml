import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import fcq

// `proceed` carries the plan (JSON, see logmove.rs), which the caller runs.
AppDialog {
    id: dlg
    objectName: "bringover"
    property bool firstStart: false
    property bool copyOnly: false
    property string startFolder: ""
    signal declined(bool forever)
    signal proceed(string plan)

    windowSize: Qt.size(580, 700)
    width: Math.min(parent.width - 40, 580)
    title: copyOnly ? qsTr("Copy into %1's format").arg(Qt.application.displayName) : qsTr("Bring over from F-Chat")
    closePolicy: Popup.CloseOnEscape
    contentHeight: column.implicitHeight

    property var folders: []
    property int selected: -1
    readonly property var folder: folders[selected] ?? null
    property var counts: ({})
    property string backupDir: ""
    readonly property real folderBytes: folder?.bytes ?? 0
    readonly property string logMode: folderBytes <= 0 ? "" : firstStart ? (keepRadio.checked ? "keep" : "copy") : (copyOnly || logsBox.checked ? "copy" : "")
    readonly property real noteIndent: copyOnly ? 0 : logsBox.indicator.width + logsBox.spacing
    property int shown: 0
    readonly property real free: { void shown; return backupDir ? Desktop.freeSpace(backupDir) : 0 }
    /// `null` until copying is chosen and while it runs. `{failed: true}` if it couldn't be worked
    /// out.
    property var estimate: null
    readonly property bool estimated: estimate !== null && estimate.failed !== true
    readonly property real zipBytes: estimated ? estimate.zip : folderBytes
    function startEstimate() {
        if (logMode !== "copy" || estimate !== null || poll.running) return
        Desktop.bringEstimate(folder.path)
        poll.restart()
    }
    onLogModeChanged: startEstimate()

    function facts(f) {
        if (!f.found) return qsTr("Nothing found there.")
        const date = f.newest > 0 ? Colors.date(f.newest) : ""
        return f.bytes > 0 ? qsTr("%n character(s), %1 of logs, the newest from %2", "", f.characters).arg(Desktop.humanSize(f.bytes)).arg(date)
                           : qsTr("%n character(s), no logs", "", f.characters)
    }
    function select(i) {
        selected = i
        counts = folder?.found ? JSON.parse(Desktop.bringCounts(folder.path)) : {}
        estimate = null
        poll.stop()
        Desktop.bringEstimateCancel()
        logsBox.checked = folderBytes > 0
        keepRadio.checked = true
        for (const b of [pinsBox, adsBox, statusBox, eiconsBox, hiddenBox]) b.checked = true
        startEstimate()
    }
    Timer {
        id: poll
        interval: 300
        repeat: true
        onTriggered: {
            const e = JSON.parse(Desktop.bringEstimateStatus())
            if (!e.done) return
            stop()
            dlg.estimate = e.failed ? { failed: true } : e
        }
    }
    onClosed: { poll.stop(); Desktop.bringEstimateCancel() }
    function reselect() { const i = selected; selected = -2; selected = i }
    function load() {
        ++shown
        const list = JSON.parse(Desktop.bringSources()).filter(f => f.found)
        list.push({ id: "other", path: "", found: false, characters: 0, bytes: 0, newest: 0 })
        folders = list
        let best = 0
        list.forEach((f, i) => { if (f.found && f.newest > (list[best].newest ?? 0)) best = i })
        backupDir = Desktop.downloadsDir()
        backupBox.checked = true
        const at = startFolder === "" ? -1 : list.findIndex(f => f.path === startFolder)
        if (startFolder !== "" && at < 0) {
            list[list.length - 1] = JSON.parse(Desktop.bringSurvey(startFolder))
            folders = list
            return select(list.length - 1)
        }
        select(at >= 0 ? at : list[best].found ? best : -1)
    }
    onAboutToShow: { dontAsk.checked = false; load() }

    readonly property bool anything: folder?.found === true && (logMode !== "" || (pinsBox.visible && pinsBox.checked) || (adsBox.visible && adsBox.checked)
        || (statusBox.visible && statusBox.checked) || (eiconsBox.visible && eiconsBox.checked) || (hiddenBox.visible && hiddenBox.checked))

    function plan() {
        return JSON.stringify({
            kind: "import", folder: folder.path, logs: logMode, backup: backupBox.checked && logMode === "copy", backupDir: backupDir,
            choice: { pins: pinsBox.checked, recent: pinsBox.checked, ads: adsBox.checked, status: statusBox.checked, eicons: eiconsBox.checked, hidden: hiddenBox.checked }
        })
    }

    ColumnLayout {
        id: column
        width: parent.width
        spacing: 6
        Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: dlg.firstStart ? qsTr("Logs and settings from other F-Chat clients were found. Bring them over before you log in?")
                                 : dlg.copyOnly ? qsTr("Copy the logs kept in F-Chat's folder into %1's format, and bring its settings over.").arg(Qt.application.displayName)
                                                : qsTr("Bring logs and settings over from another F-Chat client.")
        }

        Label { text: qsTr("Folder"); font.bold: true; Layout.topMargin: 6 }
        ButtonGroup { id: group }
        Repeater {
            model: dlg.folders
            ColumnLayout {
                id: entry
                required property var modelData
                required property int index
                visible: modelData.found || modelData.id === "other"
                spacing: 0
                RadioButton {
                    id: radio
                    ButtonGroup.group: group
                    objectName: "folder-" + entry.modelData.id
                    text: entry.modelData.id === "fchat" ? qsTr("F-Chat (3.0, Rising, Frolic)") : entry.modelData.id === "horizon" ? qsTr("Horizon") : qsTr("Another folder…")
                    checked: dlg.selected === entry.index
                    onClicked: entry.modelData.id === "other" ? picker.open() : dlg.select(entry.index)
                }
                Label {
                    Layout.leftMargin: radio.indicator.width + radio.spacing + 6
                    Layout.fillWidth: true
                    visible: entry.modelData.path !== ""
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    opacity: 0.7
                    text: entry.modelData.path
                }
                Label {
                    Layout.leftMargin: radio.indicator.width + radio.spacing + 6
                    Layout.fillWidth: true
                    visible: entry.modelData.path !== ""
                    wrapMode: Text.Wrap
                    opacity: 0.7
                    text: dlg.facts(entry.modelData)
                }
            }
        }
        FolderDialog {
            id: picker
            title: qsTr("Another folder")
            onAccepted: {
                const path = Desktop.localPath(selectedFolder.toString())
                const f = JSON.parse(Desktop.bringSurvey(path))
                const list = dlg.folders.slice()
                list[list.length - 1] = f
                dlg.folders = list
                dlg.select(list.length - 1)
            }
            onRejected: dlg.reselect()
        }

        Label { text: qsTr("Logs"); font.bold: true; Layout.topMargin: 6; visible: dlg.folderBytes > 0 }
        ButtonGroup { id: logGroup }
        RadioButton {
            id: keepRadio
            objectName: "keepLogs"
            ButtonGroup.group: logGroup
            visible: dlg.firstStart && dlg.folderBytes > 0
            checked: true
            text: qsTr("Keep using this folder for logs")
        }
        Label {
            Layout.leftMargin: keepRadio.indicator.width + keepRadio.spacing
            Layout.fillWidth: true
            visible: keepRadio.visible
            wrapMode: Text.Wrap
            opacity: 0.7
            text: qsTr("Shares only logs with those clients. %1's settings are independent.").arg(Qt.application.displayName)
        }
        RadioButton {
            id: copyRadio
            objectName: "copyLogs"
            ButtonGroup.group: logGroup
            visible: keepRadio.visible
            text: qsTr("Copy the logs into %1's format").arg(Qt.application.displayName)
        }
        CheckBox {
            id: logsBox
            objectName: "importLogs"
            visible: !dlg.firstStart && !dlg.copyOnly && dlg.folderBytes > 0
            text: qsTr("Copy the logs into %1's format").arg(Qt.application.displayName)
        }
        Label {
            objectName: "copyLine"
            Layout.fillWidth: true
            visible: dlg.copyOnly && dlg.folderBytes > 0
            wrapMode: Text.Wrap
            text: qsTr("The logs are copied into %1's format.").arg(Qt.application.displayName)
        }
        Label {
            Layout.leftMargin: dlg.noteIndent
            Layout.fillWidth: true
            visible: copyRadio.visible || dlg.logMode === "copy"
            wrapMode: Text.Wrap
            opacity: 0.7
            text: qsTr("They can be exported back later. Old logs aren't automatically deleted.")
        }
        Label {
            objectName: "storeLine"
            Layout.leftMargin: dlg.noteIndent
            Layout.fillWidth: true
            visible: dlg.logMode === "copy" && dlg.estimate?.failed !== true
            wrapMode: Text.Wrap
            opacity: 0.7
            text: dlg.estimated ? qsTr("%1's store needs at most about %2.").arg(Qt.application.displayName).arg(Desktop.humanSize(dlg.estimate.store)) : qsTr("Computing size…")
        }

        Label {
            text: qsTr("For every character")
            font.bold: true
            Layout.topMargin: 6
            visible: pinsBox.visible || adsBox.visible || statusBox.visible || eiconsBox.visible || hiddenBox.visible
        }
        CheckBox { id: pinsBox; objectName: "importPins"; visible: (dlg.counts.pins ?? 0) > 0; checked: true; text: qsTr("Pinned and recent conversations (%1)").arg(dlg.counts.pins) }
        CheckBox { id: adsBox; objectName: "importAds"; visible: (dlg.counts.ads ?? 0) > 0; checked: true; text: qsTr("Ads (%1)").arg(dlg.counts.ads) }
        CheckBox { id: statusBox; objectName: "importStatus"; visible: (dlg.counts.status ?? 0) > 0; checked: true; text: qsTr("Status history (%1)").arg(dlg.counts.status) }
        CheckBox { id: eiconsBox; objectName: "importEicons"; visible: (dlg.counts.eicons ?? 0) > 0; checked: true; text: qsTr("Favorite eicons (%1)").arg(dlg.counts.eicons) }
        CheckBox { id: hiddenBox; objectName: "importHidden"; visible: (dlg.counts.hidden ?? 0) > 0; checked: true; text: qsTr("Hidden users (now global, no longer per-character) (%1)").arg(dlg.counts.hidden) }

        CheckBox { id: backupBox; objectName: "importBackup"; visible: dlg.logMode === "copy"; Layout.topMargin: 6; text: qsTr("Back up first"); checked: true }
        RowLayout {
            visible: backupBox.visible
            Layout.leftMargin: backupBox.indicator.width + backupBox.spacing
            Layout.fillWidth: true
            enabled: backupBox.checked
            Label { Layout.fillWidth: true; textFormat: Text.PlainText; elide: Text.ElideMiddle; text: qsTr("A ZIP of the folder, in %1").arg(dlg.backupDir) }
            PushButton { text: qsTr("Change…"); icon.name: "document-open-folder"; onClicked: backupPicker.open() }
        }
        Label {
            objectName: "backupLine"
            Layout.leftMargin: backupBox.indicator.width + backupBox.spacing
            Layout.fillWidth: true
            visible: backupBox.visible && backupBox.checked && dlg.folder?.found === true
            wrapMode: Text.Wrap
            opacity: 0.7
            color: dlg.free < dlg.zipBytes ? Colors.negative : palette.windowText
            text: dlg.estimate?.failed === true ? qsTr("The folder takes %1; %2 free there.").arg(Desktop.humanSize(dlg.folderBytes)).arg(Desktop.humanSize(dlg.free))
                : dlg.estimated ? qsTr("The backup takes about %1; %2 free there.").arg(Desktop.humanSize(dlg.zipBytes)).arg(Desktop.humanSize(dlg.free))
                : qsTr("Computing the backup's size; %1 free there.").arg(Desktop.humanSize(dlg.free))
        }
        FolderDialog {
            id: backupPicker
            title: qsTr("Backup location")
            currentFolder: Desktop.fileUrl(dlg.backupDir)
            onAccepted: dlg.backupDir = Desktop.localPath(selectedFolder.toString())
        }

        Label {
            Layout.fillWidth: true
            Layout.topMargin: 6
            visible: !dlg.firstStart
            wrapMode: Text.Wrap
            text: qsTr("Continue restarts %1 (your characters are logged out).").arg(Qt.application.displayName)
        }
        // Not a dialog button: above the buttons, as KDE's message boxes have it.
        CheckBox { id: dontAsk; objectName: "importDontAsk"; visible: dlg.firstStart; Layout.topMargin: 6; text: qsTr("Don't ask again") }
    }

    footer: DialogButtons {
        PushButton { objectName: "importNotNow"; text: dlg.firstStart ? qsTr("Not now") : qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        PushButton { objectName: "importContinue"; text: qsTr("Continue"); icon.name: "dialog-ok-apply"; enabled: dlg.anything; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
    }
    onAccepted: proceed(plan())
    onRejected: declined(dontAsk.checked)
}
