import QtQuick
import fcq
import fcq.native

Item {
    id: root
    required property var target
    required property var client
    property var host: null
    property string conversation: ""
    property alias preview: format.preview
    property bool fixes: client.settings.input_fixes !== false
    property bool spellAllowed: true
    readonly property alias openTags: format.openTags
    function dimmedFrom() { return format.dimmedFrom() }
    anchors.fill: parent

    readonly property var syntax: JSON.parse(client.bbcodeSyntax())
    InputFormat {
        id: format
        colors: Object.keys(root.syntax.colors)
        tags: root.syntax.tags
        document: root.target.textDocument
        fixes: root.fixes
        analysis: (text, from, to) => root.client.inputAnalysis(root.conversation, text, from, to)
        spellcheck: root.spellAllowed && root.client.settings.spellcheck === true && Desktop.spellSupported()
        spellLanguage: root.client.settings.spellcheck_language || ""
        cursorPosition: root.target.cursorPosition
        selectionStart: root.target.selectionStart
        selectionEnd: root.target.selectionEnd
        onLaidOut: Qt.callLater(root.relayout)
        onImagesChanged: Qt.callLater(root.relayout)
    }
    Connections {
        target: root.client
        function onColorsRevisionChanged() { format.refresh() }
    }
    Loader {
        active: format.spellcheck
        source: "SpellMenu.qml"
        onLoaded: { item.target = root.target; item.format = format }
    }

    property var spots: []
    function relayout() {
        const side = format.imageSide
        spots = format.images.map(i => {
            const r = target.positionToRectangle(i.at)
            return { x: r.x, y: r.y + r.height - side, src: i.source, spoiler: i.spoiler }
        })
    }
    Connections {
        target: root.target
        function onContentHeightChanged() { Qt.callLater(root.relayout) }
        function onWidthChanged() { Qt.callLater(root.relayout) }
        function onTextChanged() { Qt.callLater(root.relayout) }
    }
    function frameSizes() { const out = []; for (let i = 0; i < eicons.count; ++i) { const s = eicons.itemAt(i).frameSize; out.push(s.width + "x" + s.height) } return out.join(",") }
    Repeater {
        id: eicons
        model: root.spots.length
        EiconImage {
            required property int index
            readonly property var spot: root.spots[index] ?? { x: 0, y: 0, src: "" }
            x: spot.x
            y: spot.y
            width: format.imageSide
            height: format.imageSide
            source: spot.src
            opacity: spot.spoiler ? 0.45 : 1
        }
    }

    property string hovered: ""
    function hover(link) {
        if (link === hovered) return
        hovered = link
        host?.linkHover?.(link, null, root)
    }
    HoverHandler {
        enabled: format.preview && root.host !== null
        onPointChanged: {
            const p = point.position
            const at = root.target.positionAt(p.x, p.y)
            const r = root.target.positionToRectangle(at)
            const over = p.y >= r.y && p.y < r.y + r.height
            root.hover(over ? format.linkAt(p.x >= r.x ? at : at - 1) : "")
        }
        onHoveredChanged: if (!hovered) root.hover("")
    }
    MouseArea {
        anchors.fill: parent
        enabled: format.preview && root.host !== null
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        cursorShape: Qt.IBeamCursor
        onPressed: (mouse) => mouse.accepted = root.hovered !== "" && (mouse.button === Qt.MiddleButton || (mouse.modifiers & Qt.AltModifier) !== 0)
        onClicked: root.host?.linkPin?.(root.hovered, root)
    }
}
