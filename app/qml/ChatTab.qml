import QtQuick
import QtQuick.Layouts
import QtMultimedia
import fcq
import fcq.native

Item {
    id: tab
    property alias client: chatClient
    property bool active: false
    readonly property string title: chatClient.character || chatClient.account || qsTr("Login")
    signal notify(string title, string body, string key, string avatar)
    signal restartSuggested()
    signal restartRequested()
    property bool held: false
    property var taken: []
    signal closeRequested()
    signal logoutRequested()

    Rectangle { anchors.fill: parent; color: palette.window }

    ChatClient {
        id: chatClient
        onNotified: (title, body, key, avatar) => tab.notify(title, body, key, avatar)
        onSoundRequested: (file, volume) => {
            sound.stop()
            sound.audioOutput.volume = volume / 100
            sound.source = file
            sound.play()
        }
    }
    MediaPlayer { id: sound; audioOutput: AudioOutput {} }
    IdleWatch {
        minutes: chatClient.character ? chatClient.settings.idle_minutes ?? 0 : 0 // qmllint disable unresolved-type
        onIdleChanged: chatClient.setIdle(idle)
    }
    onActiveChanged: chatClient.setFocused(active)

    RowModel { id: conversationRows; roles: Desktop.roles("conversations") }
    RowModel { id: channelRows; roles: Desktop.roles("channels") }
    RowModel { id: friendRows; roles: Desktop.roles("friends") }
    readonly property color background: palette.window
    onBackgroundChanged: chatClient.setBackground(String(background))
    Component.onCompleted: {
        chatClient.setBackground(String(background))
        chatClient.bind(conversationRows, channelRows, friendRows)
    }

    ScreenDialog {
        id: logs
        objectName: "logs"
        client: tab.client
        title: view.item ? view.item.title : qsTr("Logs")
        sourceComponent: LogViewer { client: tab.client; previews: chatPage; chat: chatClient.phase === "connected" ? chatPage : null; onCloseRequested: logs.close() }
    }
    Lazy { id: settings; host: tab; component: Component { SettingsDialog { client: tab.client; onRestartSuggested: tab.restartSuggested(); onRestartRequested: tab.restartRequested() } } }
    function openSettings() { settings.open() }

    function openLogs(character, key) {
        logs.open()
        logs.view.item.openFor(character, key)
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: ({ "login": 0, "logging-in": 0, "characters": 1 })[chatClient.phase] ?? 2
        LoginPage { client: chatClient; held: tab.held; onLogsRequested: tab.openLogs(""); onSettingsRequested: tab.openSettings() }
        CharacterPage { client: chatClient; taken: tab.taken; onLogsRequested: tab.openLogs(""); onSettingsRequested: tab.openSettings() }
        ChatPage {
            id: chatPage
            client: chatClient
            conversations: conversationRows
            channels: channelRows
            friends: friendRows
            settingsDialog: settings
            onLogoutRequested: tab.logoutRequested()
            onLogsRequested: (key) => tab.openLogs(chatClient.character, key)
        }
    }
}
