import fcq
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    required property var client
    signal logsRequested()
    signal settingsRequested()
    property bool held: false
    property bool auto: false
    Connections {
        target: client
        function onPhaseChanged() { if (client.phase === "login") auto = false }
        // The keyring answers later (it may ask to be unlocked first).
        function onSavedPasswordLoaded(name, saved) {
            if (name !== account.text) return
            if (!password.text) password.text = saved
            if (auto && saved && client.phase === "login") client.login(name, saved, true)
            else auto = false
        }
    }
    function start() {
        if (!account.text) return
        auto = remember.checked && client.autoLogin() && client.phase === "login"
        client.loadSavedPassword(account.text)
    }
    Component.onCompleted: if (!held) start()
    onHeldChanged: if (!held) start()
    BusyIndicator { anchors.centerIn: parent; running: visible; visible: parent.auto }
    ColumnLayout {
        visible: !parent.auto
        enabled: !parent.held
        anchors.centerIn: parent
        width: 320
        spacing: 8
        Label { text: qsTr("Log in to F-Chat"); font.pointSize: Colors.basePt * 1.6; Layout.alignment: Qt.AlignHCenter }
        TextField {
            id: account
            Layout.fillWidth: true
            placeholderText: qsTr("Account")
            text: client.account
            onEditingFinished: if (!password.text) client.loadSavedPassword(text)
        }
        TextField {
            id: password
            Layout.fillWidth: true
            placeholderText: qsTr("Password")
            echoMode: TextInput.Password
            onAccepted: if (login.enabled) login.clicked()
        }
        CheckBox {
            id: remember
            objectName: "remember"
            text: qsTr("Remember password")
            checked: client.rememberPassword()
            onToggled: client.setRememberPassword(checked)
        }
        CheckBox {
            text: qsTr("Log in automatically")
            enabled: remember.checked
            checked: remember.checked && client.autoLogin()
            onToggled: client.setAutoLogin(checked)
        }
        PushButton {
            id: login
            Layout.fillWidth: true
            text: client.phase === "logging-in" ? qsTr("Logging In…") : qsTr("Log In")
            icon.source: Desktop.ownIcon("right-to-bracket", String(palette.buttonText))
            enabled: client.phase === "login" && account.text && password.text
            onClicked: client.login(account.text, password.text, remember.checked)
        }
        Label { textFormat: Text.PlainText; text: client.error; color: Colors.negative; wrapMode: Text.Wrap; Layout.fillWidth: true; visible: text }
        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            PushButton { text: qsTr("Browse Logs"); icon.name: "view-history"; flat: true; onClicked: logsRequested() }
            PushButton { objectName: "settingsButton"; text: qsTr("Settings…"); icon.name: "configure"; flat: true; onClicked: settingsRequested() }
        }
    }
}
