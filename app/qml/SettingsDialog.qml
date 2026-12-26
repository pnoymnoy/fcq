import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
import fcq

AppDialog {
    id: dlg
    objectName: "settings"
    title: qsTr("Settings")
    fits: Qt.size(760, 600)
    // The contents reach the edges. Not `padding`: FluentWinUI3 pads the title by it.
    topPadding: 0; bottomPadding: 0; leftPadding: 0; rightPadding: 0
    // As a window it blocks every other window while open (Qt makes a modal popup window
    // application-modal).
    modal: true
    standardButtons: mine ? Dialog.Close : Dialog.Close | Dialog.RestoreDefaults
    onReset: restoreDefaults.open()

    // Texts come from core/examples/i18n_strings.rs (for lupdate). Pages keep their English names
    // as ids.
    readonly property var schema: {
        const s = JSON.parse(client.settingsSchema())
        const tr = (text) => text ? qsTranslate("Settings", text).replace("%1", Qt.application.displayName) : text
        for (const e of s.settings) {
            e.label = tr(e.label)
            e.description = tr(e.description)
            if (e.kind.hint) e.kind.hint = tr(e.kind.hint)
            if (e.kind.options) e.kind.options = e.kind.options.map(o => [o[0], tr(o[1])])
        }
        return s
    }
    property int scope: 0
    readonly property bool mine: scope === 1 && client.character !== ""
    property string page: "General"
    readonly property var pages: schema.pages.filter(p => !mine || schema.settings.some(s => s.page === p && s.scope === "character"))
    readonly property var shown: schema.settings.filter(s => s.page === page && (!mine || s.scope === "character"))
    onPagesChanged: if (pages.indexOf(page) < 0) page = pages[0]

    function value(key) { return (mine ? client.settings : client.globalSettings)[key] }
    function set(key, v) { if (mine) client.setOverride(key, v); else client.setSetting(key, v) }
    function own(key) { return client.settings._overrides?.includes(key) === true }
    function usable(key) {
        switch (key) {
        case "font_size": return value("custom_font_size") === true
        case "idle_minutes": return Desktop.idleSupported()
        case "idle_with_timer": return Desktop.idleSupported() && value("idle_minutes") > 0
        case "show_avatar_in_message":
        case "show_avatar_near_input": return value("show_avatars") === true
        case "spellcheck_language": return value("spellcheck") === true
        case "sound_volume": return value("play_sound") === true
        case "always_notify": return value("notifications") === true || value("play_sound") === true
        case "notify_friend_sign_in": return value("notifications") === true
        case "link_preview_volume":
        case "gallery_dl_program": return value("link_preview") === true
        case "update_gallery_dl": return value("link_preview") === true && !value("gallery_dl_program")
        case "proxy_address": return value("proxy_mode") === "manual"
        default: return true
        }
    }
    function describe(entry, v) {
        switch (entry.kind.type) {
        case "switch": return v ? qsTr("on") : qsTr("off")
        case "choice": return (entry.kind.options.find(o => o[0] === v) ?? [v, v])[1]
        case "words": return (v ?? []).join(", ") || qsTr("none")
        default: return Array.isArray(v) ? v.join(", ") || qsTr("none") : String(v ?? "") || qsTr("empty")
        }
    }

    signal restartSuggested()
    signal restartRequested()
    property string pendingAtOpen: ""
    onOpened: pendingAtOpen = client.pendingRestart()
    onClosed: {
        const now = client.pendingRestart()
        if (now !== "" && now !== pendingAtOpen) restartSuggested()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        Scope.Bar { dialog: dlg; visible: client.character !== "" }
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0
            FontMetrics { id: pageFont }
            ListView {
                Layout.preferredWidth: Math.max(170, ...dlg.pages.map(p => Math.ceil(pageFont.advanceWidth(qsTranslate("Settings", p))) + 40))
                Layout.fillHeight: true
                model: dlg.pages
                clip: true
                ScrollBar.vertical: ScrollBar {}
                delegate: ItemDelegate {
                    required property string modelData
                    width: ListView.view.width
                    text: qsTranslate("Settings", modelData)
                    highlighted: modelData === dlg.page
                    onClicked: dlg.page = modelData
                    // FluentWinUI3 marks the current page with nothing in high contrast: use its
                    // bar in the selection color, as WinUI does.
                    Rectangle {
                        visible: Colors.highContrast && parent.highlighted
                        x: 4; width: 3; height: 16; radius: 1.5
                        anchors.verticalCenter: parent.verticalCenter
                        color: palette.highlight
                    }
                }
            }
            Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: palette.mid }
            ScrollArea {
                id: area
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: area.availableWidth - 24
                    x: 12
                    spacing: 8
                    Item { implicitHeight: 4 }
                    Scope.Note { dialog: dlg }
                    Repeater {
                        model: dlg.shown
                        delegate: ColumnLayout {
                            id: row
                            required property var modelData
                            readonly property var entry: modelData
                            readonly property string type: entry.kind.type
                            /// The control's tooltip (Qt 6.12 shows a ToolTip.text on hover and
                            /// long press by itself) and its screen-reader description.
                            readonly property string about: entry.description
                            readonly property string label: entry.restart ? qsTr("%1 (after restart)").arg(entry.label) : entry.label
                            readonly property var value: dlg.value(entry.key)
                            readonly property bool own: dlg.own(entry.key)
                            readonly property bool bold: dlg.mine && own
                            readonly property bool active: dlg.usable(entry.key)
                            Layout.fillWidth: true
                            spacing: 2

                            Component {
                                id: checkRow
                                CheckBox {
                                    text: row.label
                                    ToolTip.text: row.about; Accessible.description: row.about
                                    font.bold: row.bold
                                    checked: row.value === true
                                    onToggled: dlg.set(row.entry.key, checked)
                                    // A long label wraps (KDE's style does, FluentWinUI3 elides).
                                    Component.onCompleted: contentItem.wrapMode = Text.Wrap
                                }
                            }
                            Component {
                                id: numberRow
                                RowLayout {
                                    Label { text: row.label; font.bold: row.bold; wrapMode: Text.Wrap; Layout.fillWidth: true }
                                    SpinBox {
                                        ToolTip.text: row.about; Accessible.description: row.about
                                        Layout.preferredWidth: Math.max(implicitWidth, 110)
                                        from: row.entry.kind.min
                                        to: row.entry.kind.max
                                        editable: true
                                        value: row.value ?? 0
                                        onValueModified: dlg.set(row.entry.key, value)
                                    }
                                }
                            }
                            Component {
                                id: choiceRow
                                RowLayout {
                                    Label { text: row.label; font.bold: row.bold; wrapMode: Text.Wrap; Layout.fillWidth: true }
                                    KeyComboBox {
                                        model: row.entry.kind.options.map(o => o[1])
                                        ToolTip.text: row.about; Accessible.description: row.about
                                        currentIndex: Math.max(0, row.entry.kind.options.findIndex(o => o[0] === row.value))
                                        onActivated: (i) => dlg.set(row.entry.key, row.entry.kind.options[i][0])
                                    }
                                }
                            }
                            Component {
                                id: textRow
                                ColumnLayout {
                                    id: field
                                    readonly property bool words: row.type === "words"
                                    Label { text: row.label; font.bold: row.bold; wrapMode: Text.Wrap; Layout.fillWidth: true }
                                    property string problem: ""
                                    RowLayout {
                                        TextField {
                                            id: edit
                                            ToolTip.text: row.about; Accessible.description: row.about
                                            Layout.fillWidth: true
                                            placeholderText: row.entry.kind.hint
                                            text: field.words ? (row.value ?? []).join(", ") : row.value ?? ""
                                            onTextEdited: field.problem = ""
                                            onEditingFinished: {
                                                const v = field.words ? text.split(",").map(s => s.trim()).filter(s => s !== "") : text.trim()
                                                const p = field.words ? "" : client.settingProblem(row.entry.key, v)
                                                field.problem = p === "address" ? qsTr("Not host:port or user:password@host:port.") : p === "folder" ? qsTr("Not an absolute folder.") : ""
                                                if (p === "") dlg.set(row.entry.key, v)
                                            }
                                        }
                                    }
                                    Label {
                                        visible: text !== ""
                                        Layout.fillWidth: true
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                        text: field.problem
                                        color: Colors.negative
                                    }
                                }
                            }
                            Component {
                                id: folderRow
                                ColumnLayout {
                                    readonly property bool file: row.type === "file"
                                    readonly property string shown: row.value || row.entry.kind.default
                                    Label { text: row.label; font.bold: row.bold; wrapMode: Text.Wrap; Layout.fillWidth: true }
                                    RowLayout {
                                        TextField {
                                            Layout.fillWidth: true
                                            readOnly: true
                                            ToolTip.text: row.about; Accessible.description: row.about
                                            text: shown
                                            placeholderText: qsTr("Not found")
                                        }
                                        PushButton { text: qsTr("Browse…"); icon.name: "document-open-folder"; onClicked: file ? filePicker.open() : picker.open() }
                                        IconButton {
                                            visible: !!row.value
                                            icon.name: "edit-undo"
                                            text: file ? qsTr("Use the default program") : qsTr("Use the default folder")
                                            onClicked: dlg.set(row.entry.key, "")
                                        }
                                    }
                                    FolderDialog {
                                        id: picker
                                        title: row.label
                                        currentFolder: Desktop.fileUrl(shown)
                                        onAccepted: dlg.set(row.entry.key, Desktop.localPath(selectedFolder.toString()))
                                    }
                                    FileDialog {
                                        id: filePicker
                                        title: row.label
                                        currentFolder: Desktop.fileUrl(shown.replace(/[\\/][^\\/]*$/, ""))
                                        onAccepted: dlg.set(row.entry.key, Desktop.localPath(selectedFile.toString()))
                                    }
                                }
                            }
                            Component {
                                id: customRow
                                Loader {
                                    active: dlg.visible
                                    source: row.entry.kind.component + ".qml"
                                    onLoaded: { item.label = row.label; item.key = row.entry.key; item.dialog = dlg }
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Loader {
                                    Layout.fillWidth: true
                                    enabled: row.active
                                    sourceComponent: ({ "switch": checkRow, "number": numberRow, "choice": choiceRow, "text": textRow, "words": textRow, "folder": folderRow, "file": folderRow, "custom": customRow })[row.type]
                                }
                                Scope.Undo {
                                    visible: row.bold
                                    onClicked: client.clearOverride(row.entry.key)
                                }
                            }
                            Label {
                                visible: row.entry.key === "idle_minutes" && !Desktop.idleSupported()
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                opacity: 0.7
                                text: qsTr("Your desktop doesn't tell %1 when you're away.").arg(Qt.application.displayName)
                            }
                            Scope.Overridden {
                                dialog: dlg
                                visible: !dlg.mine && row.own
                                Layout.leftMargin: row.type === "switch" ? 20 : 0
                                value: visible ? dlg.describe(row.entry, client.settings[row.entry.key]) : ""
                            }
                        }
                    }

                    LogTransfer {
                        visible: dlg.page === "Logs" && !dlg.mine
                        Layout.fillWidth: true
                        client: dlg.client
                        onRestartRequested: dlg.restartRequested()
                    }

                    ColumnLayout {
                        id: hiddenBox
                        visible: dlg.page === "Hidden" && !dlg.mine
                        Layout.fillWidth: true
                        readonly property var users: dlg.visible && dlg.page === "Hidden" ? client.settings._hidden_users ?? [] : []
                        onUsersChanged: {
                            for (let i = hiddenModel.count - 1; i >= 0; i--)
                                if (!users.includes(hiddenModel.get(i).who)) hiddenModel.remove(i)
                            users.forEach((w, i) => { if (i >= hiddenModel.count || hiddenModel.get(i).who !== w) hiddenModel.insert(i, { who: w }) })
                        }
                        ListModel { id: hiddenModel }
                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: qsTr("Hidden characters' ads are not shown, and they don't appear in search."); wrapMode: Text.Wrap; Layout.fillWidth: true }
                            PushButton { objectName: "unhideAll"; visible: hiddenModel.count > 0; text: qsTr("Unhide All…"); icon.name: "edit-clear-all"; onClicked: unhideAll.open() }
                        }
                        Label { visible: hidden.count === 0; text: qsTr("Nobody. Hide someone from their right-click menu."); opacity: 0.7 }
                        // Its own scrolling list so only the rows on screen are made: a row per
                        // hidden user took a noticeable moment with hundreds.
                        GridView {
                            id: hidden
                            objectName: "hiddenUsers"
                            model: hiddenModel
                            clip: true
                            readonly property int columns: Math.max(1, Math.floor(width / 200))
                            cellWidth: width / columns
                            cellHeight: fontMetrics.height + 14
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.min(contentHeight, area.availableHeight - hiddenBox.y - y - 12)
                            ScrollBar.vertical: ScrollBar {}
                            FontMetrics { id: fontMetrics }
                            delegate: RowLayout {
                                required property string who
                                width: hidden.cellWidth - 16
                                height: hidden.cellHeight
                                Label { text: who; textFormat: Text.PlainText; elide: Text.ElideRight; Layout.fillWidth: true }
                                IconButton {
                                    objectName: "unhide"
                                    icon.name: "window-close"
                                    text: qsTr("Unhide %1").arg(who)
                                    Accessible.name: text
                                    onClicked: client.toggleHidden(who)
                                }
                            }
                        }
                    }
                    ColumnLayout {
                        visible: dlg.page === "About"
                        Layout.fillWidth: true
                        Image {
                            source: "qrc:/qt/qml/fcq/icons/logo-256.png"
                            Layout.preferredWidth: 128
                            Layout.preferredHeight: implicitHeight * 128 / implicitWidth
                            mipmap: true
                        }
                        Label { text: Qt.application.displayName + " " + Qt.application.version; font.bold: true; font.pointSize: Colors.basePt * 1.4 }
                        Label { text: qsTr("The Qtest F-Chat client."); wrapMode: Text.Wrap; Layout.fillWidth: true }
                        Label {
                            visible: Desktop.homepage() !== ""
                            textFormat: Text.StyledText
                            text: "<a href='%1'>%1</a>".arg(Desktop.homepage())
                            onLinkActivated: (link) => Qt.openUrlExternally(link)
                            HoverHandler { cursorShape: parent.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor }
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            textFormat: Text.StyledText
                            onLinkActivated: (link) => Qt.openUrlExternally(link)
                            HoverHandler { cursorShape: parent.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor }
                            text: qsTr("Modelled on F-Chat Rising <a href='https://github.com/FatCatClient/fchat-rising'>(archive)</a>, which was based on the <a href='https://github.com/f-list/chat3client'>F-Chat 3.0 client</a> by F-List.")
                                + "<br><br>" + qsTr("License: <a href='https://opensource.org/license/mit'>MIT</a>")
                                + "<br>" + qsTr("Built with <a href='https://www.qt.io'>Qt</a> (The Qt Company Ltd and other contributors), <a href='https://www.gnu.org/licenses/lgpl-3.0.html'>LGPL 3.0</a>")
                                + "<br>" + qsTr("Some toolbar icons: <a href='https://fontawesome.com'>Font Awesome Free</a>, <a href='https://creativecommons.org/licenses/by/4.0/'>CC BY 4.0</a>")
                                + (["windows", "osx"].includes(Qt.platform.os) ? "" : "<br>" + qsTr("Other icons outside KDE's style: <a href='https://invent.kde.org/frameworks/breeze-icons'>Breeze</a> by KDE, <a href='https://www.gnu.org/licenses/lgpl-3.0.html'>LGPL 3.0</a>"))
                                + "<br>" + qsTr("Sounds: <a href='https://invent.kde.org/plasma/ocean-sound-theme'>Ocean</a> by Guilherme Marçal Silva (KDE), <a href='https://creativecommons.org/licenses/by-sa/4.0/'>CC BY-SA 4.0</a>")
                                + "<br>" + qsTr("Themes from the F-Chat 3.0 client by F-List")
                                + (Desktop.licenses() ? "<br><br><a href='%1'>%2</a>".arg(Desktop.licenses()).arg(qsTr("All licenses")) : "")
                        }
                    }
                    Item { implicitHeight: 4 }
                }
            }
        }
    }

    AppDialog {
        id: unhideAll
        objectName: "unhideall"
        client: dlg.client
        modal: true
        windowSize: Qt.size(460, 0)
        width: Math.min(parent.width - 40, 460)
        title: qsTr("Unhide All?")
        standardButtons: Dialog.Cancel
        onAccepted: client.unhideAll()
        footer: DialogButtons {
            PushButton { text: qsTr("Unhide All"); icon.name: "edit-clear-all"; DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole }
        }
        Item {
            implicitHeight: unhideText.implicitHeight
            Label {
                id: unhideText
                width: unhideAll.textWidth
                wrapMode: Text.Wrap
                text: qsTr("All %n hidden character(s) will be unhidden. Their ads and search results will show again.", "", hiddenModel.count)
            }
        }
    }
    AppDialog {
        id: restoreDefaults
        objectName: "restoredefaults"
        client: dlg.client
        // Over Settings (which blocks every other window): modal too, or as a window it takes no clicks.
        modal: true
        title: qsTr("Restore Defaults?")
        standardButtons: Dialog.RestoreDefaults | Dialog.Cancel
        onReset: { client.restoreDefaults(characters.checked); close() }
        onOpened: characters.checked = false
        ColumnLayout {
            Label { text: qsTr("Every setting goes back to its default for all characters."); wrapMode: Text.Wrap }
            CheckBox { id: characters; text: qsTr("Also remove every character's own settings") }
        }
    }
}
