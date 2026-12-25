import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import fcq

// `proceed` carries the plan (JSON, see logmove.rs).
AppDialog {
    id: dlg
    objectName: "exportlogs"
    signal proceed(string plan)
    property bool useFolder: false

    windowSize: Qt.size(560, 440)
    width: Math.min(parent.width - 40, 560)
    title: useFolder ? qsTr("Use F-Chat's folder (and format) again") : qsTr("Export to F-Chat format")
    closePolicy: Popup.CloseOnEscape
    contentHeight: column.implicitHeight

    property var folders: []
    property int selected: 0
    property string other: ""
    property string backupDir: ""
    readonly property string target: folders[selected]?.id === "other" ? other : folders[selected]?.path ?? ""
    property int shown: 0
    readonly property real storeBytes: { void shown; return Desktop.storeSize() }
    readonly property real free: { void shown; return backupDir ? Desktop.freeSpace(backupDir) : 0 }
    function reselect() { const i = selected; selected = -2; selected = i }
    onAboutToShow: {
        ++shown
        const list = JSON.parse(Desktop.bringSources()).filter(f => f.id === "fchat" || f.found)
        list.push({ id: "other", path: "" })
        folders = list
        selected = 0
        other = ""
        backupDir = Desktop.downloadsDir()
        backupBox.checked = true
    }

    ColumnLayout {
        id: column
        width: parent.width
        spacing: 6
        Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: (dlg.useFolder ? qsTr("Writes what the folder lacks of the logs of every character into it, then keeps logs there, in F-Chat's format, shared with F-Chat 3.0, Rising, Frolic and Horizon.")
                                 : qsTr("Writes the logs of every character in F-Chat's format, so F-Chat 3.0, Rising, Frolic or Horizon can read them."))
                  + " " + qsTr("Close other F-Chat clients first.")
        }
        Label { text: qsTr("Folder"); font.bold: true; Layout.topMargin: 6 }
        ButtonGroup { id: group }
        Repeater {
            model: dlg.folders
            ColumnLayout {
                id: entry
                required property var modelData
                required property int index
                spacing: 0
                RadioButton {
                    id: radio
                    ButtonGroup.group: group
                    objectName: "target-" + entry.modelData.id
                    text: entry.modelData.id === "fchat" ? qsTr("F-Chat (3.0, Rising, Frolic)") : entry.modelData.id === "horizon" ? qsTr("Horizon") : qsTr("Another folder…")
                    checked: dlg.selected === entry.index
                    onClicked: entry.modelData.id === "other" ? picker.open() : dlg.selected = entry.index
                }
                Label {
                    Layout.leftMargin: radio.indicator.width + radio.spacing + 6
                    Layout.fillWidth: true
                    visible: text !== ""
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    opacity: 0.7
                    text: entry.modelData.id === "other" ? dlg.other : entry.modelData.path
                }
            }
        }
        FolderDialog {
            id: picker
            title: qsTr("Another folder")
            onAccepted: { dlg.other = Desktop.localPath(selectedFolder.toString()); dlg.selected = dlg.folders.length - 1 }
            onRejected: dlg.reselect()
        }

        CheckBox { id: backupBox; objectName: "exportBackup"; Layout.topMargin: 6; text: qsTr("Back up first"); checked: true }
        RowLayout {
            Layout.leftMargin: backupBox.indicator.width + backupBox.spacing
            Layout.fillWidth: true
            enabled: backupBox.checked
            Label { Layout.fillWidth: true; textFormat: Text.PlainText; elide: Text.ElideMiddle; text: qsTr("A ZIP of %1's log store, in %2").arg(Qt.application.displayName).arg(dlg.backupDir) }
            PushButton { text: qsTr("Change…"); icon.name: "document-open-folder"; onClicked: backupPicker.open() }
        }
        Label {
            Layout.leftMargin: backupBox.indicator.width + backupBox.spacing
            Layout.fillWidth: true
            visible: backupBox.checked
            wrapMode: Text.Wrap
            opacity: 0.7
            color: dlg.free < dlg.storeBytes * 2 ? Colors.negative : palette.windowText
            text: qsTr("The store takes %1; %2 free there.").arg(Desktop.humanSize(dlg.storeBytes)).arg(Desktop.humanSize(dlg.free))
        }
        FolderDialog {
            id: backupPicker
            title: qsTr("Folder for the backup")
            currentFolder: Desktop.fileUrl(dlg.backupDir)
            onAccepted: dlg.backupDir = Desktop.localPath(selectedFolder.toString())
        }
        Label {
            Layout.fillWidth: true
            Layout.topMargin: 6
            visible: dlg.useFolder
            wrapMode: Text.Wrap
            text: qsTr("Continue restarts %1 (your characters are logged out).").arg(Qt.application.displayName)
        }
    }

    footer: DialogButtons {
        PushButton { objectName: "exportCancel"; text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        PushButton { objectName: "exportGo"; text: dlg.useFolder ? qsTr("Continue") : qsTr("Export"); icon.name: dlg.useFolder ? "dialog-ok-apply" : "document-export"; enabled: dlg.target !== ""; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
    }
    function plan() { return JSON.stringify({ kind: useFolder ? "folder" : "export", folder: target, backup: backupBox.checked, backupDir: backupDir }) }
    onAccepted: proceed(plan())
}
