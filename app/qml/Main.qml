import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import fcq
import fcq.native

ApplicationWindow {
    id: win
    visible: true
    title: tabs.itemAt(stack.currentIndex)?.client.character ?? ""

    width: 1100
    height: 750
    readonly property var first: tabs.count > 0 ? tabs.itemAt(0)?.client ?? null : null
    Component.onCompleted: {
        Qt.callLater(startBringOver)
        const c = first
        if (!c) return
        const kept = c.dialogSize("main").split(",").map(Number)
        if (kept.length === 2 && kept[0] >= minimumWidth && kept[1] >= minimumHeight) { width = kept[0]; height = kept[1] }
        if (c.globalSettings.window_maximized === true) showMaximized()
    }
    Timer {
        id: keepSize
        interval: 1000
        onTriggered: {
            const c = win.first
            if (!c) return
            if (win.visibility === Window.Windowed) c.setDialogSize("main", win.width, win.height)
            const max = win.visibility === Window.Maximized
            if ((win.visibility === Window.Windowed || max) && c.globalSettings.window_maximized !== max) c.setSetting("window_maximized", max)
        }
    }
    onWidthChanged: keepSize.restart()
    onHeightChanged: keepSize.restart()
    onVisibilityChanged: keepSize.restart()
    // Not show(): that's showNormal(), which unmaximizes.
    function bringBack() {
        if (!visible || visibility === Window.Minimized) visibility = first?.globalSettings.window_maximized === true ? Window.Maximized : Window.Windowed
        raise()
        requestActivate()
    }
    minimumWidth: 800
    minimumHeight: 560

    // The custom text size: platform themes such as qt6ct give some controls fonts of their own,
    // which break inheritance.
    Binding { target: Colors; property: "customPt"; value: win.customPt }
    Binding { target: Colors; property: "window"; value: win.palette.window }
    Binding { target: Colors; property: "base"; value: win.palette.base }
    Binding { target: Colors; property: "clockFormat"; value: first?.globalSettings.clock || "system" }
    readonly property bool separate: first?.startupSettings.separate_windows === true
    readonly property real customPt: first?.startupSettings.custom_font_size === true ? first.startupSettings.font_size : 0
    Binding on font.pointSize { when: win.customPt > 0; value: win.customPt }

    property bool bringing: Desktop.bringStart() !== ""
    function startBringOver() {
        if (Desktop.storeProblem() !== "") problemPrompt.open()
        const kind = Desktop.bringStart()
        if (kind === "ask") bring.open()
        else if (kind === "run") transfer.run("")
    }
    Lazy {
        id: bring
        host: stack
        component: Component {
            BringOverDialog {
                client: win.first
                firstStart: true
                onDeclined: (forever) => { if (forever) Desktop.bringDecline(); win.bringing = false }
                onProceed: (plan) => transfer.run(plan)
            }
        }
    }
    Lazy {
        id: transfer
        host: stack
        component: Component { TransferProgress { client: win.first; onFinished: win.bringing = false } }
        function run(plan) { get().run(plan) }
    }
    Prompt {
        id: problemPrompt
        separate: win.separate
        title: qsTr("Log store can't be opened")
        standardButtons: Dialog.Ok
        contentWidth: Math.min(problem.implicitWidth, 420)
        Label {
            id: problem
            width: problemPrompt.availableWidth
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: qsTr("%1's log store can't be opened: %2").arg(Qt.application.displayName).arg(Desktop.storeProblem()) + "\n\n" + qsTr("Logs are kept in the F-Chat 3.0 folder for this session. Please resolve the error and import logs from F-Chat.")
        }
    }

    readonly property int maxCharacters: 5
    ListModel { id: tabModel; ListElement { uid: 0 } }
    property int nextUid: 1
    // A click on a notification carries no id, so it opens the latest one's conversation.
    property var lastNotice: null
    function quit() { Qt.quit() }

    header: TabBar {
        id: bar
        rightPadding: (plusTab.visible ? plusTab.width : 0) + (updateButton.visible ? updateButton.width : 0)
        // availableWidth causes a binding loop
        readonly property real tabShare: Math.floor((win.width - leftPadding - rightPadding - spacing * (tabModel.count - 1)) / tabModel.count)
        Repeater {
            model: tabModel
            AppTabButton {
                id: tabButton
                required property int index
                readonly property var tab: tabs.count > index ? tabs.itemAt(index) : null
                readonly property string character: tab ? tab.client.character : ""
                // Not `text`: some styles (KDE's) paint that themselves, beside our avatar and label.
                readonly property string title: tab ? tab.title : ""
                Accessible.name: title
                // Own padding: some styles (Fusion) leave none, putting the avatar on the edge.
                leftPadding: 8
                rightPadding: closer.visible ? closer.width + 12 : 8
                width: Math.min(leftPadding + name.x + name.implicitWidth + rightPadding, bar.tabShare)
                contentItem: Row {
                    spacing: 6
                    opacity: tabButton.textOpacity
                    Avatar {
                        visible: tabButton.character !== ""
                        name: tabButton.character
                        size: 18
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Label {
                        id: name
                        width: tabButton.availableWidth - x
                        text: tabButton.title
                        elide: Text.ElideRight
                        font.bold: tabButton.tab?.client.unread ?? false
                        color: tabButton.tab?.client.mentions ? Colors.positive : palette.buttonText
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
                TapHandler { acceptedButtons: Qt.MiddleButton; onTapped: win.closeTab(tabButton.index) }
                IconButton {
                    id: closer
                    visible: tabModel.count > 1 || tabButton.character !== ""
                    icon.name: "window-close"
                    text: qsTr("Close tab")
                    ToolTip.text: tabButton.checked ? text + " (" + closeTabKey.nativeText + ")" : text
                    width: 24
                    height: 24
                    // Not the style's: FluentWinUI3's left the icon a dot at this size.
                    leftPadding: 6; rightPadding: 6; topPadding: 6; bottomPadding: 6
                    focusPolicy: Qt.NoFocus
                    anchors.right: parent.right
                    anchors.rightMargin: 4
                    anchors.verticalCenter: parent.verticalCenter
                    onClicked: win.closeTab(tabButton.index)
                }
            }
        }
    }

    // Outside the bar's model: never the current tab.
    TabButton {
        id: plusTab
        objectName: "newTab"
        parent: bar
        x: bar.leftPadding + bar.contentWidth
        y: bar.topPadding
        height: bar.contentHeight
        checkable: false
        // Not `text` or `icon`: KDE's style paints those itself.
        Accessible.name: qsTr("New Tab")
        ToolTip.text: Accessible.name + " (" + newTabKey.nativeText + ")"
        ToolTip.visible: hovered
        visible: tabModel.count < win.maxCharacters
        focusPolicy: Qt.NoFocus
        onClicked: win.newTab()
        contentItem: Item {
            implicitWidth: 16
            implicitHeight: 16
            IconImage {
                anchors.centerIn: parent
                width: 16
                height: 16
                sourceSize: Qt.size(16, 16)
                name: "list-add"
                color: palette.buttonText
                opacity: plusTab.hovered ? 1 : 0.65
            }
        }
    }

    property var newRelease: null
    Timer {
        interval: 24 * 3600 * 1000
        repeat: true
        triggeredOnStart: true
        running: win.first !== null
        onTriggered: {
            if (win.first.globalSettings.check_updates === true) win.first.checkUpdates()
            if (win.first.globalSettings.update_gallery_dl === true && win.first.globalSettings.link_preview === true) win.first.updateTools()
        }
    }
    Connections { target: win.first; function onNewerRelease(version, page) { win.newRelease = { version, page } } }
    ToolButton {
        id: updateButton
        parent: bar
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        visible: win.newRelease !== null && win.first?.globalSettings.check_updates === true
        icon.name: "system-software-update"
        text: qsTr("Update Available")
        focusPolicy: Qt.NoFocus
        ToolTip.text: qsTr("%1 %2 is out. Click to open download or view changes.").arg(Qt.application.displayName).arg(win.newRelease?.version ?? "")
        ToolTip.visible: hovered
        onClicked: Qt.openUrlExternally(win.newRelease.page)
    }

    readonly property var loggedIn: {
        const out = []
        for (let i = 0; i < tabs.count; ++i) if (tabs.itemAt(i)?.client.character) out.push(tabs.itemAt(i).client.character)
        return out
    }
    function newTab() {
        if (tabModel.count >= win.maxCharacters) return
        tabModel.append({ uid: win.nextUid++ })
        bar.currentIndex = tabModel.count - 1
    }
    Shortcut { id: newTabKey; sequences: [StandardKey.AddTab]; onActivated: win.newTab() }
    Shortcut { sequences: [StandardKey.NextChild]; onActivated: bar.setCurrentIndex((bar.currentIndex + 1) % tabModel.count) }
    Shortcut { sequences: [StandardKey.PreviousChild, "Ctrl+Backtab"]; onActivated: bar.setCurrentIndex((bar.currentIndex - 1 + tabModel.count) % tabModel.count) }
    Shortcut { id: closeTabKey; sequences: [StandardKey.Close]; onActivated: win.closeTab(stack.currentIndex) }
    Shortcut { sequences: [StandardKey.Preferences]; onActivated: tabs.itemAt(stack.currentIndex).openSettings() }
    Shortcut { sequences: [StandardKey.Quit]; onActivated: win.askQuit() }
    function askQuit() {
        if (win.connectedCount() === 0) return win.quit()
        if (!win.visible) win.bringBack()
        confirm.ask(qsTr("Quit %1?").arg(Qt.application.displayName), qsTr("Your characters will be logged out."), qsTr("Quit"), win.quit)
    }

    StackLayout {
        id: stack
        anchors.fill: parent
        currentIndex: Math.max(0, Math.min(bar.currentIndex, tabModel.count - 1))
        Repeater {
            id: tabs
            model: tabModel
            ChatTab {
                required property int index
                active: win.active && stack.currentIndex === index
                held: win.bringing
                taken: win.loggedIn
                onNotify: (title, body, key, avatar) => { win.lastNotice = { tab: this, key: key }; tray.showMessage(title, body, avatar) }
                onRestartSuggested: restartPrompt.open()
                onRestartRequested: win.restart()
                onCloseRequested: win.closeTab(index)
                onLogoutRequested: win.logOut(this)
            }
        }
    }

    function closeTab(i) {
        const t = tabs.itemAt(i)
        if (!t) return
        const name = t.client.character
        if (name === "") { if (tabModel.count > 1) removeTab(t); return }
        confirm.ask(qsTr("Log %1 Out?").arg(name), qsTr("Closing this tab logs %1 out.").arg(name), qsTr("Log Out"), () => win.removeTab(t))
    }
    function logOut(t) {
        const name = t.client.character
        confirm.ask(qsTr("Log %1 Out?").arg(name), qsTr("%1 is still connected to chat. Would you like to disconnect?").arg(name), qsTr("Log Out"), () => t.client.disconnect())
    }
    function removeTab(t) {
        const i = t.index
        if (lastNotice?.tab === t) lastNotice = null
        t.client.disconnect()
        if (tabModel.count === 1) tabModel.append({ uid: win.nextUid++ })
        tabModel.remove(i)
        bar.setCurrentIndex(Math.min(i, tabModel.count - 1))
    }

    readonly property var sharedProfile: sharedProfileLoader.item
    Loader {
        id: sharedProfileLoader
        active: win.separate
        sourceComponent: ProfileScreen { client: chatPage?.client ?? win.first }
    }

    Prompt {
        id: confirm
        separate: win.separate
        property var action: null
        function ask(title, text, button, action) {
            confirm.title = title
            question.text = text
            yes.text = button
            confirm.action = action
            open()
        }
        standardButtons: Dialog.Cancel
        onAccepted: action()
        footer: DialogButtons {
            PushButton { id: yes; icon.name: "dialog-ok-apply"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
        }
        contentWidth: Math.min(question.implicitWidth, 380)
        Label { id: question; width: confirm.availableWidth; wrapMode: Text.Wrap }
        Shortcut { sequences: ["Return", "Enter"]; enabled: confirm.opened; onActivated: confirm.accept() }
    }

    function connectedCount() {
        let n = 0
        for (let i = 0; i < tabs.count; ++i) if (tabs.itemAt(i) && ["connecting", "reconnecting", "connected"].includes(tabs.itemAt(i).client.phase)) ++n
        return n
    }

    onClosing: (close) => {
        if (connectedCount() === 0) return
        const action = first.settings.close_action
        close.accepted = false
        if (action === "quit") win.askQuit()
        else if (action === "tray" && tray.available) win.hide()
        else closePrompt.open()
    }
    function closeAs(action) {
        if (rememberClose.checked) first.setSetting("close_action", action)
        closePrompt.close()
        if (action === "tray") win.hide()
        else win.quit()
    }
    Prompt {
        id: closePrompt
        separate: win.separate
        title: qsTr("Close %1?").arg(Qt.application.displayName)
        onAboutToShow: rememberClose.checked = false
        ColumnLayout {
            Label {
                Layout.maximumWidth: 380
                wrapMode: Text.Wrap
                text: tray.available
                    ? qsTr("You're still connected. Keep %1 running in the system tray, or quit?").arg(Qt.application.displayName)
                    : qsTr("You're still connected. Quit %1?").arg(Qt.application.displayName)
            }
            CheckBox { id: rememberClose; visible: tray.available; text: qsTr("Remember my choice (Settings → General)") }
        }
        footer: DialogButtons {
            PushButton { text: qsTr("Keep Running in Tray"); icon.name: "window-minimize"; visible: tray.available; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole; onClicked: win.closeAs("tray") }
            PushButton { text: qsTr("Quit"); icon.name: "application-exit"; DialogButtonBox.buttonRole: DialogButtonBox.DestructiveRole; onClicked: win.closeAs("quit") }
            PushButton { text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        }
    }

    function restart() {
        first.requestRestart()
        win.quit()
    }
    Prompt {
        id: restartPrompt
        separate: win.separate
        title: qsTr("Restart %1?").arg(Qt.application.displayName)
        ColumnLayout {
            Label {
                Layout.maximumWidth: 380
                wrapMode: Text.Wrap
                text: (win.connectedCount() > 0
                    ? qsTr("Some settings you changed take effect when %1 restarts. Restarting will disconnect you from F-Chat.")
                    : qsTr("Some settings you changed take effect when %1 restarts.")).arg(Qt.application.displayName)
            }
        }
        footer: DialogButtons {
            PushButton { text: qsTr("Restart Now"); icon.name: "view-refresh"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole; onClicked: win.restart() }
            PushButton { text: qsTr("Later"); icon.name: "dialog-close"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        }
    }

    Loader { id: devMain; active: Desktop.dev; source: "DevMain.qml" }

    Tray {
        id: tray
        tooltip: Qt.application.displayName
        onActivated: { win.bringBack(); win.lastNotice = null }
        onMessageClicked: {
            win.bringBack()
            if (win.lastNotice) {
                bar.setCurrentIndex(win.lastNotice.tab.index)
                win.lastNotice.tab.client.select(win.lastNotice.key)
            }
            win.lastNotice = null
        }
        onShowRequested: win.bringBack()
        onQuitRequested: win.askQuit()
    }
}
