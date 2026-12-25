import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

Item {
    id: win
    signal closeRequested()
    property var chat: null
    property var previews: null
    property var client: null
    readonly property string title: qsTr("Logs") + (browser.character ? " — " + browser.character : "") + (browser.conversationName ? " — " + browser.conversationName : "")
    focus: true
    Keys.onEscapePressed: closeRequested()

    Rectangle { anchors.fill: parent; color: palette.window }

    property string pendingPlace: ""
    function openFor(character, key) {
        browser.useDirectory(client ? client.exportDirectory() : "")
        pendingCharacter = character
        pendingPlace = character && key ? character + "/" + key : ""
        browser.refresh()
        convList.forceActiveFocus()
    }
    property string pendingCharacter: ""
    Connections {
        target: browser
        function onRefreshed() {
            if (win.pendingCharacter && browser.characters.indexOf(win.pendingCharacter) >= 0) browser.openCharacter(win.pendingCharacter)
            win.pendingCharacter = ""
        }
    }
    Connections {
        target: conversations
        function onCountChanged() {
            for (let i = 0; win.pendingPlace && i < conversations.count; ++i)
                if (conversations.get(i, "place") === win.pendingPlace) {
                    browser.openConversation(win.pendingPlace)
                    win.pendingPlace = ""
                    convList.forceActiveFocus()
                }
        }
    }

    LogBrowser { id: browser; objectName: "logBrowser" }
    Connections {
        target: win.client
        function onColorsRevisionChanged() { browser.renderAgain() }
    }
    QtObject {
        id: linkHost
        function linkClicked(link) { if (win.chat) win.chat.linkClicked(link); else if (/^https?:\/\//i.test(link)) Qt.openUrlExternally(link) }
        function linkHover(link, scenePos, from) { win.previews?.previewHover(link, from, false) }
        function linkPin(link, from) { win.previews?.linkPin(link, from) }
        function linkMenuFor(link, from) { win.previews?.linkMenuFor(link, from) }
        function userClicked(name, key) { win.chat?.userClicked(name, key) }
        function userMenuFor(name, key, from) { win.chat?.userMenuFor(name, key, from) }
    }

    property string typed: ""
    Timer { id: forgetTyped; interval: 1000; onTriggered: win.typed = "" }
    function typeAhead(event, rows, role, open) {
        if (event.text < " " || (event.modifiers & ~Qt.ShiftModifier) !== 0) return
        event.accepted = true
        typed += event.text.toLowerCase()
        forgetTyped.restart()
        for (let i = 0; i < rows.count; ++i)
            if (String(rows.get(i, role)).toLowerCase().startsWith(typed)) return open(i)
    }

    property string pendingScope: ""
    function startExport(scope) {
        const remembered = browser.exportFormat()
        if (remembered) return browser.exportLogs(scope, remembered, client ? client.exportDirectory() : "")
        pendingScope = scope
        fcqFormat.checked = true
        remember.checked = false
        formatDialog.open()
    }
    function finishExport() {
        const format = fcqFormat.checked ? "fcq" : f30Format.checked ? "html" : "txt"
        formatDialog.close()
        if (remember.checked) browser.rememberExport(format)
        browser.exportLogs(pendingScope, format, client ? client.exportDirectory() : "")
    }
    AppDialog {
        id: formatDialog
        objectName: "exportFormat"
        client: win.client
        windowSize: Qt.size(460, 0)
        width: Math.min(parent.width - 40, 460)
        title: qsTr("Export Logs")
        contentHeight: formatColumn.implicitHeight
        footer: DialogButtons {
            PushButton { objectName: "exportGo"; text: qsTr("Export"); icon.name: "document-export"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole; onClicked: win.finishExport() }
            PushButton { text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        }
        ColumnLayout {
            id: formatColumn
            width: parent.width
            spacing: 0
            ButtonGroup { id: formats }
            RadioButton { id: fcqFormat; objectName: "formatFcq"; ButtonGroup.group: formats; text: qsTr("HTML (%1)").arg(Qt.application.displayName) }
            Label { text: qsTr("One page with search"); opacity: 0.7; wrapMode: Text.Wrap; Layout.fillWidth: true; Layout.leftMargin: fcqFormat.indicator.width + fcqFormat.spacing + 6 }
            RadioButton { id: f30Format; objectName: "formatF30"; ButtonGroup.group: formats; text: qsTr("HTML (F-Chat 3.0)"); Layout.topMargin: 6 }
            Label { text: qsTr("F-Chat 3.0's HTML files, with formatting"); opacity: 0.7; wrapMode: Text.Wrap; Layout.fillWidth: true; Layout.leftMargin: f30Format.indicator.width + f30Format.spacing + 6 }
            RadioButton { id: txtFormat; objectName: "formatTxt"; ButtonGroup.group: formats; text: qsTr("Plain Text"); Layout.topMargin: 6 }
            Label { text: qsTr("F-Chat 3.0's text files"); opacity: 0.7; wrapMode: Text.Wrap; Layout.fillWidth: true; Layout.leftMargin: txtFormat.indicator.width + txtFormat.spacing + 6 }
            CheckBox { id: remember; text: qsTr("Remember my choice (Settings → Logs)"); Layout.topMargin: 10 }
        }
    }
    AppDialog {
        id: confirmAll
        objectName: "exportAll"
        client: win.client
        windowSize: Qt.size(460, 0)
        width: Math.min(parent.width - 40, 460)
        title: qsTr("Export All Logs")
        footer: DialogButtons {
            PushButton { text: qsTr("Export"); icon.name: "document-export"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
            PushButton { text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        }
        onAccepted: win.startExport("character")
        Item {
            implicitHeight: allText.implicitHeight
            Label { id: allText; width: confirmAll.textWidth; wrapMode: Text.Wrap; text: qsTr("Export all logs of %1? With a lot of logs this takes a while.").arg(browser.character) }
        }
    }
    AppDialog {
        id: confirmFix
        objectName: "fixlogs"
        client: win.client
        windowSize: Qt.size(460, 0)
        width: Math.min(parent.width - 40, 460)
        title: qsTr("Fix Logs")
        footer: DialogButtons {
            PushButton { text: qsTr("Fix Logs"); icon.name: "tools-wizard"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
            PushButton { text: qsTr("Cancel"); icon.name: "dialog-cancel"; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
        }
        onAccepted: browser.fixLogs()
        Item {
            implicitHeight: fixText.implicitHeight
            Label { id: fixText; width: confirmFix.textWidth; wrapMode: Text.Wrap; text: qsTr("Repair the logs of %1? Close other F-Chat clients first.").arg(browser.character) }
        }
    }
    RowModel { id: conversations; roles: Desktop.roles("logConversations") }
    RowModel { id: days; roles: Desktop.roles("logDays") }
    RowModel { id: messages; roles: Desktop.roles("messages").concat(["day"]) }
    Component.onCompleted: browser.bind(conversations, days, messages)

    Layout.minimumWidth: page.Layout.minimumWidth + 12
    Layout.minimumHeight: page.Layout.minimumHeight + 12
    ColumnLayout {
        id: page
        anchors.fill: parent
        anchors.margins: 6
        RowLayout {
            Label { text: qsTr("Character:") }
            KeyComboBox {
                Layout.preferredWidth: 220
                model: browser.characters
                currentIndex: model.indexOf(browser.character)
                onActivated: { browser.openCharacter(currentText); convList.forceActiveFocus() }
            }
            Label { text: browser.root; opacity: 0.6; elide: Text.ElideMiddle; Layout.fillWidth: true }
            BusyIndicator { running: browser.busy; visible: running; Layout.preferredHeight: 24; Layout.preferredWidth: 24 }
            PushButton {
                text: qsTr("Export ▾")
                icon.name: "document-export"
                enabled: browser.character !== "" && !browser.busy && !browser.exporting
                onClicked: exportMenu.popup()
                AppMenu {
                    id: exportMenu
                    MenuItem { text: qsTr("This Day"); enabled: browser.day >= 0; onTriggered: win.startExport("day") }
                    MenuItem { text: qsTr("This Conversation"); enabled: browser.conversation !== ""; onTriggered: win.startExport("conversation") }
                    MenuItem { text: qsTr("All of %1").arg(browser.character); onTriggered: browser.exportFormat() ? confirmAll.open() : win.startExport("character") }
                }
            }
            PushButton {
                objectName: "fixLogs"
                visible: browser.folder
                text: qsTr("Fix Logs…")
                icon.name: "tools-wizard"
                enabled: browser.character !== "" && !browser.busy
                onClicked: confirmFix.open()
            }
            PushButton { text: qsTr("Reload"); icon.name: "view-refresh"; ToolTip.text: reloadKey.nativeText; ToolTip.visible: hovered; onClicked: browser.refresh() }
            Shortcut { id: reloadKey; sequences: [StandardKey.Refresh]; enabled: win.visible; onActivated: browser.refresh() }
            IconButton { icon.name: "window-close"; text: qsTr("Close"); onClicked: win.closeRequested() }
        }
        Label { textFormat: Text.PlainText; text: browser.error; color: Colors.negative; visible: text !== ""; wrapMode: Text.Wrap; Layout.fillWidth: true }
        RowLayout {
            visible: browser.exporting
            BusyIndicator { running: browser.exporting; Layout.preferredHeight: 24; Layout.preferredWidth: 24 }
            Label { objectName: "exportProgress"; textFormat: Text.PlainText; text: browser.progress; Layout.fillWidth: true }
            PushButton { objectName: "exportCancel"; text: qsTr("Cancel"); icon.name: "dialog-cancel"; onClicked: browser.cancelExport() }
        }
        RowLayout {
            visible: browser.notice !== ""
            Label { textFormat: Text.PlainText; text: browser.notice; wrapMode: Text.Wrap; Layout.fillWidth: true }
            PushButton {
                visible: browser.saved !== ""
                text: qsTr("Open folder")
                icon.name: "folder-open"
                onClicked: Qt.openUrlExternally(Desktop.fileUrl(browser.saved.replace(/[\\/][^\\/]*$/, "")))
            }
        }

        RowLayout {
            TextField {
                id: searchField
                objectName: "logSearch"
                placeholderText: qsTr("Search logs")
                Layout.fillWidth: true
                readonly property bool tooShort: text.trim().length > 0 && text.trim().length < 3
                onTextChanged: searchTimer.restart()
                Timer { id: searchTimer; interval: 300; onTriggered: browser.query = searchField.tooShort ? "" : searchField.text }
                Keys.onEscapePressed: (event) => { if (text) text = ""; else event.accepted = false }
            }
            IconButton {
                visible: searchField.text !== ""
                icon.name: "window-close"
                text: qsTr("Clear search")
                onClicked: { searchField.text = ""; searchField.forceActiveFocus() }
            }
            KeyComboBox {
                model: [qsTr("This conversation"), qsTr("All %1 logs").arg(browser.character), qsTr("All logs")]
                currentIndex: model ? browser.scope : 0 // a new model resets it
                onActivated: (i) => browser.scope = i
            }
            Label {
                textFormat: Text.PlainText
                text: searchField.tooShort ? qsTr("Type 3 or more letters") : browser.searching ? qsTr("Searching…")
                    : !browser.query ? "" : browser.more ? qsTr("%n+ found", "", browser.found) : qsTr("%n found", "", browser.found)
                opacity: 0.6
            }
        }

        Splitter {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                SplitView.preferredWidth: 230
                TextField {
                    placeholderText: qsTr("Filter conversations")
                    Layout.fillWidth: true
                    onTextChanged: convFilterTimer.restart()
                    Timer { id: convFilterTimer; interval: 150; onTriggered: browser.conversationFilter = parent.text }
                    Keys.onDownPressed: convList.forceActiveFocus()
                }
                ScrollArea {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    ListView {
                        id: convList
                        objectName: "convList"
                        clip: true
                        activeFocusOnTab: true
                        model: conversations
                        Keys.onUpPressed: browser.stepConversation(-1)
                        Keys.onDownPressed: browser.stepConversation(1)
                        Keys.onPressed: (event) => win.typeAhead(event, conversations, "name", (i) => browser.openConversation(conversations.get(i, "place")))
                        Keys.onRightPressed: dayList.forceActiveFocus()
                        Connections {
                            target: browser
                            function onConversationIndexChanged() {
                                if (browser.conversationIndex >= 0) convList.positionViewAtIndex(browser.conversationIndex, ListView.Contain)
                            }
                        }
                        delegate: ItemDelegate {
                            required property string place
                            required property string name
                            required property string kind
                            required property int hits
                            width: ListView.view.width
                            focusPolicy: Qt.NoFocus
                            text: (kind === "channel" ? "# " : kind === "console" ? "⌂ " : "") + name
                            contentItem: RowLayout {
                                Label { id: convName; text: parent.parent.text; textFormat: Text.PlainText; elide: Text.ElideRight; Layout.fillWidth: true }
                                Label { visible: hits >= 0; text: hits; opacity: 0.6 }
                            }
                            // The whole name where it's cut off (Qt 6.12's automatic tooltips didn't show here).
                            PlainToolTip { visible: parent.hovered && convName.truncated; plainText: name }
                            highlighted: place === browser.conversation
                            onClicked: { browser.openConversation(place); convList.forceActiveFocus() }
                        }
                    }
                }
                Label { text: qsTr("%n conversation(s)", "", conversations.count); opacity: 0.6 }
            }

            ColumnLayout {
                SplitView.preferredWidth: 200
                KeyComboBox {
                    Layout.fillWidth: true
                    model: [qsTr("Newest first"), qsTr("Biggest first"), qsTr("Most long posts first")]
                    currentIndex: browser.sort
                    onActivated: (i) => browser.sort = i
                    ToolTip.text: qsTr("Long posts: messages of 300 characters or more.")
                }
                ScrollArea {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                ListView {
                    id: dayList
                    objectName: "dayList"
                    clip: true
                    activeFocusOnTab: true
                    model: days
                    Keys.onUpPressed: browser.stepDay(-1)
                    Keys.onDownPressed: browser.stepDay(1)
                    Keys.onPressed: (event) => win.typeAhead(event, days, "label", (i) => browser.openDay(days.get(i, "day")))
                    Keys.onLeftPressed: convList.forceActiveFocus()
                    Connections {
                        target: browser
                        function onDayIndexChanged() {
                            if (browser.dayIndex >= 0) dayList.positionViewAtIndex(browser.dayIndex, ListView.Contain)
                        }
                    }
                    delegate: ItemDelegate {
                        required property int day
                        required property string label
                        required property int hits
                        required property int index
                        width: ListView.view.width
                        focusPolicy: Qt.NoFocus
                        text: label
                        contentItem: RowLayout {
                            Label { id: dayLabel; text: parent.parent.text; textFormat: Text.PlainText; elide: Text.ElideRight; Layout.fillWidth: true }
                            Label { visible: hits >= 0; text: qsTr("%n found", "", hits); textFormat: Text.PlainText; opacity: 0.6 }
                        }
                        ToolTip.text: label
                        ToolTip.visible: hovered && dayLabel.truncated
                        highlighted: index === browser.dayIndex
                        onClicked: { browser.openDay(day); dayList.forceActiveFocus() }
                    }
                }
                }
            }

            ColumnLayout {
                SplitView.fillWidth: true
                PushButton {
                    visible: browser.query !== "" && browser.reading
                    text: qsTr("Back to Results")
                    icon.name: "go-previous"
                    onClicked: browser.showResults()
                }
                ScrollArea {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    ListView {
                        id: logList
                        objectName: "logList"
                        clip: true
                        model: messages
                        Connections {
                            target: browser
                            function onShowRow(row) {
                                logList.shown = row
                                logList.showRow()
                                // Again once the rows before it are made: until then the list only
                                // guesses their heights, and a line far into a long day lands off.
                                Qt.callLater(logList.showRow)
                                Qt.callLater(logList.fill)
                            }
                            function onPrepended(rows) { logList.positionViewAtIndex(rows, ListView.Beginning) }
                        }
                        property int shown: -1
                        function showRow() {
                            forceLayout()
                            if (shown < 0) positionViewAtEnd()
                            else positionViewAtIndex(shown, shown === 0 ? ListView.Beginning : ListView.Center)
                        }
                        readonly property bool readingOn: browser.reading && browser.allDays && count > 0
                        function fill() {
                            if (readingOn && contentHeight < height) { browser.readOn(-1); browser.readOn(1) }
                        }
                        onCountChanged: Qt.callLater(fill)
                        section.property: "day"
                        section.delegate: Label {
                            required property string section
                            width: logList.width
                            text: section
                            textFormat: Text.PlainText
                            font.bold: true
                            padding: 4
                            background: Rectangle { color: palette.alternateBase }
                        }
                        onAtYBeginningChanged: if (atYBeginning && readingOn) browser.readOn(-1)
                        onAtYEndChanged: if (atYEnd && readingOn) browser.readOn(1)
                        onContentYChanged: dayInView.restart()
                        Timer {
                            id: dayInView
                            interval: 100
                            onTriggered: {
                                const i = logList.indexAt(0, logList.contentY + 40)
                                if (i >= 0) browser.dayInView(messages.get(i, "seq"))
                            }
                        }
                        MessageSelection { id: logSelection; list: logList; line: Component { MessageLine { required property string rank; property bool pending; rankName: rank; timeOnly: true; renderer: browser } } }
                        Keys.onPressed: (event) => {
                            const copy = Colors.copyKey(event)
                            if (copy) { logSelection.copy(copy === "bbcode"); event.accepted = true }
                        }
                        delegate: MessageLine {
                            timeOnly: true
                            selection: logSelection
                            renderer: browser
                            host: linkHost
                            showPortrait: win.previews?.portraitInMessage ?? false
                            required property string rank
                            rankName: rank
                            rightInset: goTo.visible ? goTo.width : 0
                            IconButton {
                                id: goTo
                                visible: !browser.reading
                                anchors.right: parent.right
                                anchors.top: parent.top
                                padding: 1
                                icon.name: "go-jump"
                                text: qsTr("Show in Context")
                                onClicked: browser.goTo(parent.index)
                            }
                        }
                    }
                }
                Label { visible: browser.reading; text: qsTr("%n message(s)", "", messages.count); opacity: 0.6 }
            }
        }
    }
}
