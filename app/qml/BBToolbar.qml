import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

// 3.0's BBCode buttons and Ctrl shortcuts (bbcode/editor.ts) for a TextArea.
Item {
    id: bar
    required property var target
    signal eiconRequested()
    required property var client
    property var host: null
    property string conversation: ""
    function newSnippet(text) { snippetDialog().openNow(text) }
    property bool toggled: false
    readonly property bool formatted: (client.settings.input_preview !== false) !== toggled
    implicitHeight: row.implicitHeight
    readonly property alias flow: row
    readonly property real rowHeight: buttonItems.count > 0 ? buttonItems.itemAt(0).height : 0

    readonly property var colorList: JSON.parse(client.bbcodeSyntax()).colors
    readonly property var buttons: allButtons.filter(b => (host || b.tag !== "snippets") && (conversation !== "" || b.tag !== "help"))
    readonly property var allButtons: [
        { tag: "b", label: qsTr("B"), icon: "format-text-bold", key: Qt.Key_B, tip: qsTr("Bold [b] (Ctrl+B)") },
        { tag: "i", label: qsTr("I"), icon: "format-text-italic", key: Qt.Key_I, tip: qsTr("Italic [i] (Ctrl+I)") },
        { tag: "u", label: qsTr("U"), icon: "format-text-underline", key: Qt.Key_U, tip: qsTr("Underline [u] (Ctrl+U)") },
        { tag: "s", label: qsTr("S"), icon: "format-text-strikethrough", key: Qt.Key_S, tip: qsTr("Strikethrough [s] (Ctrl+S)") },
        { tag: "color", label: qsTr("Color"), icon: "format-fill-color", key: Qt.Key_D, start: "[color=]", tip: qsTr("Color [color] (Ctrl+D): %1").arg(Object.keys(colorList).join(", ")) },
        { tag: "sup", label: "x²", icon: "format-text-superscript", key: Qt.Key_Up, tip: qsTr("Superscript [sup] (Ctrl+↑)") },
        { tag: "sub", label: "x₂", icon: "format-text-subscript", key: Qt.Key_Down, tip: qsTr("Subscript [sub] (Ctrl+↓)") },
        { tag: "url", label: qsTr("URL"), icon: "insert-link", key: Qt.Key_L, start: "[url=]", tip: qsTr("Link [url] (Ctrl+L)") },
        { tag: "user", label: qsTr("User"), source: "user", key: Qt.Key_R, tip: qsTr("Link to a character's profile [user] (Ctrl+R)") },
        { tag: "icon", label: qsTr("Icon"), source: "circle-user", key: Qt.Key_O, tip: qsTr("A character's icon, linking to their profile [icon] (Ctrl+O)") },
        { tag: "eicon", label: qsTr("Eicon"), source: "face-smile", key: Qt.Key_E, tip: qsTr("Eicon [eicon] (Ctrl+E; click to open eicon picker)") },
        { tag: "spoiler", label: qsTr("Spoiler"), icon: "view-hidden", key: Qt.Key_K, tip: qsTr("Hidden until clicked [spoiler] (Ctrl+K)") },
        { tag: "noparse", label: qsTr("Noparse"), icon: "format-text-code", key: Qt.Key_N, tip: qsTr("Show BBCode inside as plain text [noparse] (Ctrl+N)") },
        { tag: "snippets", label: qsTr("Snippets"), icon: "insert-text", tip: qsTr("Snippets") },
        { tag: "help", label: qsTr("Help"), icon: "help-contextual", tip: qsTr("Help") },
        { tag: "preview", label: qsTr("Preview"), icon: "document-preview", tip: qsTr("Preview") },
    ]

    function wrap(tag, start, inner) {
        start = start ?? "[" + tag + "]"
        const end = "[/" + tag + "]"
        const a = target.selectionStart, b = target.selectionEnd
        const text = inner ?? target.getText(a, b)
        if (b > a) target.remove(a, b)
        target.insert(a, start + text + end)
        const total = start.length + text.length + end.length
        if (b > a) target.select(a, a + total)
        else target.cursorPosition = inner !== undefined ? a + total : a + start.length - (start.endsWith("=]") ? 1 : 0)
        target.forceActiveFocus()
    }

    function shortcut(event) {
        if ((event.modifiers & (Qt.ControlModifier | Qt.ShiftModifier | Qt.AltModifier | Qt.MetaModifier)) !== Qt.ControlModifier)
            return false
        const b = buttons.find(b => b.key === event.key)
        if (!b) return false
        wrap(b.tag, b.start)
        return true
    }

    Flow {
        id: row
        width: bar.width
        spacing: 2
        Repeater {
            id: buttonItems
            model: bar.buttons
            IconButton {
                required property var modelData
                required property int index
                checkable: modelData.tag === "preview"
                checked: checkable && bar.formatted
                // Alt mnemonics only apply to buttons showing their text.
                text: modelData.label
                icon.name: modelData.icon ?? ""
                icon.source: modelData.source ? Desktop.ownIcon(modelData.source, String(palette.buttonText)) : ""
                font.bold: modelData.tag === "b"
                font.italic: modelData.tag === "i"
                font.underline: modelData.tag === "u"
                font.strikeout: modelData.tag === "s"
                focusPolicy: Qt.NoFocus
                padding: 4
                // Clicking a popup button hides its tooltip until the pointer leaves and returns.
                property bool quiet: false
                onHoveredChanged: if (!hovered) quiet = false
                ToolTip.visible: hovered && !quiet
                ToolTip.text: modelData.tip
                onClicked: { quiet = true; bar.activate(modelData, this) }
            }
        }
    }

    function activate(b, item) {
        if (b.tag === "color") colors.openAt(item)
        else if (b.tag === "snippets") snippetDialog().openNow()
        else if (b.tag === "help") { if (commands.opened) commands.close(); else commands.openAt(item) }
        else if (b.tag === "eicon") eiconRequested()
        else if (b.tag === "preview") { toggled = !toggled; target.forceActiveFocus() }
        else wrap(b.tag, b.start)
    }

    Popup {
        id: colors
        palette: ApplicationWindow.window?.palette ?? undefined
        focus: true
        function openAt(button) { parent = button; y = -implicitHeight; open() }
        padding: 4
        contentItem: Grid {
            columns: 6
            spacing: 3
            Repeater {
                model: Object.keys(bar.colorList)
                Rectangle {
                    required property string modelData
                    width: 22; height: 22
                    border.color: palette.mid
                    color: bar.colorList[modelData]
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Button
                    Accessible.name: modelData
                    function pick() { colors.close(); bar.wrap("color", "[color=" + modelData + "]") }
                    Accessible.onPressAction: pick()
                    Keys.onPressed: (event) => {
                        if (![Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space].includes(event.key)) return
                        pick()
                        event.accepted = true
                    }
                    Rectangle { anchors.fill: parent; visible: parent.activeFocus; color: "transparent"; border.color: palette.highlight; border.width: 2 }
                    ToolTip.visible: tap.hovered
                    ToolTip.text: modelData
                    HoverHandler { id: tap; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: parent.pick() }
                }
            }
        }
    }

    Popup {
        id: commands
        palette: ApplicationWindow.window?.palette ?? undefined
        property var list: []
        // A press on the button isn't outside: its click toggles the popup.
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
        function openAt(button) {
            list = JSON.parse(client.slashHelp(bar.conversation))
            parent = button
            width = Math.min(520, ApplicationWindow.window.width - 40)
            height = Math.min(list.length * 44 + 2 * padding + title.implicitHeight, ApplicationWindow.window.height * 0.6)
            y = -height
            open()
        }
        function pick(command) {
            bar.target.insert(0, "/" + command.name + " ")
            bar.target.cursorPosition = command.name.length + 2
            close()
            bar.target.forceActiveFocus()
        }
        padding: 4
        contentItem: ColumnLayout {
            Label { id: title; text: qsTr("Help"); font.bold: true; Layout.leftMargin: 4 }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: commands.list
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: rowText.implicitHeight
                    color: hover.hovered ? Qt.alpha(palette.highlight, 0.3) : "transparent"
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: commands.pick(parent.modelData) }
                    Column {
                        id: rowText
                        width: parent.width
                        Label { text: modelData.usage; font.family: "monospace"; font.bold: true; textFormat: Text.PlainText }
                        Label { text: modelData.text; width: parent.width; wrapMode: Text.Wrap; opacity: 0.7; bottomPadding: 4; textFormat: Text.PlainText }
                    }
                }
            }
        }
    }

    // By URL: the dialog contains a toolbar itself, which QML rejects as a type cycle.
    Loader { id: loader }
    function snippetDialog() {
        if (!loader.item)
            loader.setSource("qrc:/qt/qml/fcq/qml/SnippetDialog.qml", { client: bar.client, target: bar.target, host: bar.host })
        return loader.item
    }
    property alias helpPopup: commands
}
