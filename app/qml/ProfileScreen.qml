import QtQuick
import QtQuick.Controls

ScreenDialog {
    id: screen
    property var chatPage: null
    objectName: "profile"
    standardButtons: Dialog.Close
    readonly property var content: view.item
    /// Profile first, then the window: it maps with the profile drawn, not blank.
    function show(from, name) {
        const switched = chatPage && chatPage !== from
        if (switched && content) chatPage.previewOff(content)
        chatPage = from
        view.active = true
        // The same name from another character's tab: friend, bookmark and memo are that client's.
        if (switched && content.name === name) content.load(false)
        else content.open(name)
        open()
        content.forceActiveFocus()    // so Escape closes it without a click first
    }
    /// Not `reset`: Dialog has that signal.
    function forget() { close(); view.active = false }
    title: content ? content.name : ""
    onOpened: content.forceActiveFocus()
    sourceComponent: ProfileView {
        client: screen.chatPage?.client ?? null
        host: screen.chatPage
        onMessageRequested: (name) => { if (!screen.separate) screen.close(); screen.chatPage.client.openPrivate(name) }
        onCloseRequested: screen.close()
    }
}
