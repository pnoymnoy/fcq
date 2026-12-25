import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

// Moving logs between the stores runs at the next start (Continue restarts FCQ), except the export,
// which runs now.
ColumnLayout {
    id: page
    required property var client
    signal restartRequested()
    spacing: 6

    property var place: ({ backend: "store", path: "" })
    readonly property bool onFolder: place.backend === "folder"
    onVisibleChanged: if (visible) place = JSON.parse(Desktop.logPlace())
    Component.onCompleted: place = JSON.parse(Desktop.logPlace())

    Label {
        objectName: "logPlace"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        text: page.onFolder ? qsTr("Logs are kept in F-Chat's folder %1").arg(page.place.path) : qsTr("Logs are kept in %1's format").arg(Qt.application.displayName)
    }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.7
        textFormat: Text.PlainText
        text: page.onFolder ? qsTr("Other F-Chat clients read and add to logs (don't run multiple clients on the same logs at the same time). %1 keeps its own settings.").arg(Qt.application.displayName)
                            : page.place.path
    }
    Flow {
        Layout.fillWidth: true
        spacing: 6
        PushButton {
            objectName: "copyToStore"
            visible: page.onFolder
            text: qsTr("Copy into %1's log format…").arg(Qt.application.displayName)
            icon.name: "document-import"
            onClicked: { bring.copyOnly = true; bring.startFolder = page.place.path; bring.open() }
        }
        PushButton {
            objectName: "importFromFChat"
            visible: !page.onFolder
            text: qsTr("Import from F-Chat…")
            icon.name: "document-import"
            onClicked: { bring.copyOnly = false; bring.startFolder = ""; bring.open() }
        }
        PushButton { objectName: "exportToFChat"; visible: !page.onFolder; text: qsTr("Export to F-Chat 3.0 format…"); icon.name: "document-export"; onClicked: { exporter.useFolder = false; exporter.open() } }
        PushButton { objectName: "useFolderAgain"; visible: !page.onFolder; text: qsTr("Use F-Chat's folder again…"); icon.name: "folder"; onClicked: { exporter.useFolder = true; exporter.open() } }
    }

    // Opened over Settings, which blocks every other window: these must be modal too, or as windows
    // they take no clicks.
    BringOverDialog {
        id: bring
        modal: true
        client: page.client
        onProceed: (plan) => { Desktop.bringDefer(plan); page.restartRequested() }
    }
    ExportDialog {
        id: exporter
        modal: true
        client: page.client
        onProceed: (plan) => {
            if (!useFolder) return progress.run(plan)
            Desktop.bringDefer(plan)
            page.restartRequested()
        }
    }
    TransferProgress { id: progress; modal: true; client: page.client; title: qsTr("Export to F-Chat format") }
}
