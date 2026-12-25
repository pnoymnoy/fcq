import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: editor
    required property var client
    required property var host
    property string conversation: ""
    property bool snippets: true
    property bool previews: false
    property bool formatted: true
    property bool fills: false
    property real minHeight: 60
    property bool swallowTab: false
    property Item toolbarHost: null
    property alias text: area.text
    property alias placeholderText: area.placeholderText
    property color tint: "transparent"
    readonly property alias input: area
    readonly property alias toolbar: bar
    readonly property alias preview: format
    readonly property string offered: offer.visible ? offer.text : ""
    signal keyPressed(var event)

    // Not String.raw: in the Windows build it came out undefined.
    readonly property string tagSource: "\\[(\\/?)(\\w+)(?:=[^\\]]*)?\\]"
    readonly property var nextTag: new RegExp("^" + tagSource)
    readonly property var prevTag: new RegExp(tagSource + "$")
    function tab() {
        if (!format.fixes || area.selectionStart !== area.selectionEnd) return false
        const at = area.cursorPosition
        const next = nextTag.exec(area.text.substring(at))
        if (next) { area.cursorPosition = at + next[0].length; return true }
        const rest = completion()
        if (!rest) return false
        area.insert(at, rest)
        area.cursorPosition = at + rest.length
        return true
    }
    function backtab() {
        if (!format.fixes || area.selectionStart !== area.selectionEnd) return false
        const at = area.cursorPosition
        const prev = prevTag.exec(area.text.substring(0, at))
        if (prev) area.cursorPosition = at - prev[0].length
        return prev !== null
    }
    function unpair() {
        if (!format.fixes || area.selectionStart !== area.selectionEnd) return false
        const at = area.cursorPosition
        const open = prevTag.exec(area.text.substring(0, at))
        if (!open || open[1] || !area.text.substring(at).toLowerCase().startsWith("[/" + open[2].toLowerCase() + "]")) return false
        area.remove(at - open[0].length, at + open[2].length + 3)
        return true
    }
    function completion() {
        if (!format.fixes || area.selectionStart !== area.selectionEnd) return ""
        const at = area.cursorPosition
        if (nextTag.test(area.text.substring(at))) return ""
        const typed = /\[\/?\w*$/.exec(area.text.substring(0, at))?.[0] ?? ""
        const name = format.openTags.filter(t => t[1] <= at - typed.length).pop()?.[0]
        const close = name ? "[/" + name + "]" : ""
        return close.toLowerCase().startsWith(typed.toLowerCase()) ? close.slice(typed.length) : ""
    }

    BBToolbar {
        id: bar
        target: area
        client: editor.client
        conversation: editor.conversation
        host: editor.snippets ? editor.host : null
        parent: editor.toolbarHost ?? editor
        Layout.fillWidth: true
        onEiconRequested: editor.host.pickEicon((name) => bar.wrap("eicon", undefined, name))
        Binding on width { when: editor.toolbarHost !== null; value: editor.toolbarHost?.width ?? 0 } // qmllint disable Quick.layout-positioning
    }
    Item {
        id: box
        Layout.fillWidth: true
        Layout.fillHeight: editor.fills
        implicitHeight: editor.fills ? 0 : Math.max(area.implicitHeight, editor.minHeight)
        ScrollArea {
            anchors.fill: parent
            // The text wraps: a horizontal bar flashed while it took a new width, and the vertical
            // one near its threshold flickered.
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            TextArea {
                id: area
                wrapMode: TextEdit.Wrap
                // As faint as the completion below, so an empty box doesn't look typed in (Windows'
                // style draws it near the text colour, KDE's its inactive colour).
                placeholderTextColor: Qt.alpha(color, 0.45)
                // The style's frame stays. In a ScrollView the background is the view's, so it doesn't scroll.
                Rectangle {
                    parent: area.background
                    anchors.fill: parent
                    anchors.margins: 1
                    radius: 3
                    color: editor.tint
                    visible: editor.tint.a > 0
                }
                // KDE's style opens its own text menu on a right press (without our entries): its
                // handler goes.
                Component.onCompleted: {
                    for (const o of area.resources)
                        if (String(o).startsWith("QQuickTapHandler") && (o.acceptedButtons & Qt.RightButton)) o.enabled = false
                }
                Keys.onPressed: (event) => {
                    editor.keyPressed(event)
                    if (event.accepted) return
                    if (bar.shortcut(event)) { event.accepted = true; return }
                    if (event.key === Qt.Key_Tab && event.modifiers === Qt.NoModifier && (editor.tab() || editor.swallowTab)) {
                        event.accepted = true
                        return
                    }
                    if (event.key === Qt.Key_Backspace && event.modifiers === Qt.NoModifier && editor.unpair()) {
                        event.accepted = true
                        return
                    }
                    if (event.key === Qt.Key_Backtab && (editor.backtab() || editor.swallowTab)) {
                        event.accepted = true
                        return
                    }
                    if (event.matches(StandardKey.Paste)) {
                        const url = editor.host.clipboardText().trim()
                        if (editor.client.isUrl(url) && !/\[url(=[^\]]*|\])$/i.test(area.text.substring(0, area.selectionStart))) {
                            bar.wrap("url", "[url=" + url.replace(/\[/g, "%5B").replace(/\]/g, "%5D") + "]")
                            event.accepted = true
                        }
                    }
                }
                ContextMenu.menu: AppMenu {
                    AppMenuItem { text: qsTr("Undo"); icon.name: "edit-undo"; enabled: area.canUndo; onTriggered: area.undo() }
                    AppMenuItem { text: qsTr("Redo"); icon.name: "edit-redo"; enabled: area.canRedo; onTriggered: area.redo() }
                    MenuSeparator {}
                    AppMenuItem { text: qsTr("Cut"); icon.name: "edit-cut"; enabled: area.selectedText !== ""; onTriggered: area.cut() }
                    AppMenuItem { text: qsTr("Copy"); icon.name: "edit-copy"; enabled: area.selectedText !== ""; onTriggered: area.copy() }
                    AppMenuItem { text: qsTr("Paste"); icon.name: "edit-paste"; enabled: area.canPaste; onTriggered: area.paste() }
                    AppMenuItem { text: qsTr("Delete"); icon.name: "edit-delete"; enabled: area.selectedText !== ""; onTriggered: area.remove(area.selectionStart, area.selectionEnd) }
                    MenuSeparator {}
                    AppMenuItem { text: qsTr("Select All"); icon.name: "edit-select-all"; enabled: area.length > 0; onTriggered: area.selectAll() }
                    MenuSeparator { visible: editor.snippets }
                    MenuItem { visible: editor.snippets; text: qsTr("Save as Snippet"); enabled: area.selectedText !== ""; onTriggered: bar.newSnippet(area.selectedText) }
                }
                Label {
                    id: offer
                    readonly property string offered: { void area.text; void area.cursorPosition; void area.selectionEnd; return editor.completion() }
                    visible: offered !== "" && format.preview && !/^[^\n]/.test(area.text.substring(area.cursorPosition))
                    text: offered
                    textFormat: Text.PlainText
                    font: area.font
                    color: Qt.alpha(area.color, 0.45)
                    x: area.cursorRectangle.x + area.cursorRectangle.width
                    y: area.cursorRectangle.y + area.cursorRectangle.height - height
                }
                InputPreview {
                    id: format
                    target: area
                    client: editor.client
                    host: editor.previews ? editor.host : null
                    conversation: editor.conversation
                    preview: editor.formatted && bar.formatted
                    spellAllowed: editor.formatted
                }
            }
        }
    }
}
