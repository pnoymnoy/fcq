import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AppDialog {
    id: dlg
    objectName: "report"
    property var host: null
    property string key: ""
    property string target: ""
    property string error: ""
    // Requests in flight: each answer is matched to its own.
    property var sending: ({})
    property int requests: 0

    function openFor(key, name) {
        dlg.key = key
        target = name
        error = ""
        body.text = ""
        open()
    }

    width: Math.min(560, parent ? parent.width - 40 : 560)
    title: target ? qsTr("Report %1").arg(target) : qsTr("Alert the moderators")
    standardButtons: Dialog.Cancel
    onAccepted: { error = ""; sending[++requests] = true; client.report(key, target, body.text.trim(), requests) }
    footer: DialogButtons {
        PushButton { text: qsTr("Send Report"); icon.name: "mail-send"; enabled: body.text.trim() !== ""; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
    }

    readonly property var notice: client.colorsRevision < 0 ? ({}) : client.bbcode(qsTr("[color=red]Before you alert the moderators, PLEASE READ:[/color]\n"
        + "If you're just having personal trouble with someone, right-click their name and ignore them.\n"
        + "Please make sure what you're reporting is a violation of the site's [url=https://wiki.f-list.net/Code_of_Conduct]Code of Conduct[/url], otherwise nothing will be done.\n\n"
        + "This tool is intended for chat moderation. If you have a question, please visit the [url=https://wiki.f-list.net/Frequently_Asked_Questions]FAQ[/url] first, "
        + "and if that doesn't help, join [session=Helpdesk]Helpdesk[/session] and ask there. If your problem lies outside of the chat, please send in a Ticket instead.\n\n"
        + "Please provide a brief summary of your problem and the rules that have been violated.")
        + (dlg.key !== "" ? "\n" + qsTr("[color=red]Do not paste logs into the report text: the last 500 lines of this conversation are attached automatically.[/color]") : ""), [], "")

    Connections {
        target: dlg.client
        function onReported(id, err) {
            if (!dlg.sending[id]) return
            delete dlg.sending[id]
            if (err) {
                dlg.error = err
                dlg.open()
            }
        }
    }

    contentHeight: column.implicitHeight
    ColumnLayout {
        id: column
        width: parent.width
        BBText { Layout.fillWidth: true; html: dlg.notice.html; overlays: dlg.notice.overlays; host: dlg.host }
        Label {
            text: dlg.key === "" ? (dlg.target ? qsTr("Reporting: %1").arg(dlg.target) : qsTr("Reporting: no one in particular"))
                : dlg.target ? qsTr("Reporting: %1 in this conversation").arg(dlg.target) : qsTr("Reporting: no one in particular in %1").arg(dlg.client.conversationInfo(dlg.key).name ?? "")
            objectName: "reporting"
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            font.bold: true
        }
        ScrollArea {
            Layout.fillWidth: true
            Layout.preferredHeight: 120
            TextArea { id: body; objectName: "reportText"; wrapMode: TextEdit.Wrap; placeholderText: qsTr("Please describe the incident.") }
        }
        Label { visible: dlg.error !== ""; text: dlg.error; textFormat: Text.PlainText; color: Colors.negative; wrapMode: Text.Wrap; Layout.fillWidth: true }

    }
}
