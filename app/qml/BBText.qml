import QtQuick
import QtQuick.Controls
import fcq
import fcq.native

// `overlays` has one entry per placeholder: the image drawn over it.
TextEdit {
    id: te
    Binding on font.pointSize { when: Colors.customPt > 0; value: Colors.customPt }
    property string html: ""
    property var overlays: []
    property string source: ""
    property var renderer: null
    property var compose: null
    property int prefixLength: 0
    property var host: null
    property string conversation: ""
    property string messageIn: ""
    property var selection: null
    property var spots: []
    property bool htmlFollowsColors: false
    property bool longWord: false

    property var revealed: []
    property var shown: null
    onHtmlChanged: { shown = null; revealed = [] }
    onSourceChanged: { shown = null; revealed = [] }
    readonly property var current: shown ?? (html === "" && hasSource ? renderer.bbcode(source, [], messageIn) : { html: html, overlays: overlays })
    text: compose ? compose(current.html) : current.html
    readonly property bool hasSource: renderer !== null && source !== ""
    Connections {
        target: te.renderer
        ignoreUnknownSignals: true
        function onColorsRevisionChanged() { if (te.hasSource && !(te.htmlFollowsColors && te.shown === null)) te.shown = te.renderer.bbcode(te.source, te.revealed, te.messageIn) }
    }

    readOnly: true
    selectByMouse: selection === null
    persistentSelection: selection !== null
    activeFocusOnPress: selection === null
    property bool created: false
    Component.onCompleted: created = true
    wrapMode: !created ? TextEdit.NoWrap : longWord ? TextEdit.WrapAnywhere : TextEdit.Wrap
    textFormat: TextEdit.RichText
    color: palette.text
    selectionColor: palette.highlight
    selectedTextColor: palette.highlightedText

    // Placeholders are U+FAFF in the document, in the same order as `overlays`.
    function relayout() {
        // Gone meanwhile (a copy's line for a message out of view): nothing to lay out.
        if (!current) return
        const out = []
        const images = current.overlays
        if (images.length) {
            const plain = getText(0, length)
            let k = 0
            for (let p = plain.indexOf("\uFAFF", prefixLength); p >= 0 && k < images.length; p = plain.indexOf("\uFAFF", p + 1), ++k) {
                const r = positionToRectangle(p)
                out.push({ x: r.x, y: r.y, src: images[k] })
            }
        }
        if (JSON.stringify(out) !== JSON.stringify(spots)) spots = out
    }
    onTextChanged: Qt.callLater(relayout)
    onCurrentChanged: Qt.callLater(relayout)
    onContentHeightChanged: Qt.callLater(relayout)
    onWidthChanged: Qt.callLater(relayout)

    function shownSelection() { return selectedText.replace(/[\uFAFF\uFFFC\uFEFF]/g, "").replace(/[\u2028\u2029]/g, "\n") }
    function sourceOf(a, b) {
        const p = prefixLength
        const head = a < p ? getText(a, Math.min(b, p)) : ""
        const tail = b > p ? renderer.bbcodeSource(source, revealed, Math.max(a, p) - p, b - p) : ""
        return head + tail
    }
    function copySelection(asSource) {
        if (selection?.active) return selection.copy(asSource)
        if (selectionStart === selectionEnd) return
        Clipboard.setText(asSource && hasSource ? sourceOf(selectionStart, selectionEnd) : shownSelection())
    }

    function nameOf(link) { return Colors.userOf(link) }
    function activate(link) {
        if (link.startsWith("eicon:")) {
            Clipboard.setText("[eicon]" + link.slice(6) + "[/eicon]")
            copied = true
            copiedTimer.restart()
        } else if (link.startsWith("spoiler:") && hasSource) {
            revealed = revealed.concat([parseInt(link.slice(8))])
            shown = renderer.bbcode(source, revealed, messageIn)
        } else if (link.startsWith("user:") && host?.userClicked) host.userClicked(nameOf(link), conversation)
        else host?.linkClicked(link)
    }
    property point menuPoint
    function collage() {
        const p = menuPoint
        const k = spots.findIndex(s => p.x >= s.x && p.x < s.x + 50 && p.y >= s.y && p.y < s.y + 50)
        // QML's JavaScript has no matchAll.
        const all = (text, re) => { const out = []; for (let m; (m = re.exec(text)); ) out.push(m); return out }
        const tags = all(source, /\[e?icon\][^\[]*\[\/e?icon\]/gi)
        // Images and tags correspond one to one, unless noparse or the like breaks that.
        if (!hasSource || k < 0 || tags.length !== spots.length || !/^\[eicon\]/i.test(tags[k][0])) return ""
        const eicon = () => /\[eicon\][^\[]*\[\/eicon\]/gi
        const only = l => l.search(eicon()) >= 0 && l.replace(eicon(), "").trim() === ""
        const lines = source.split("\n")
        let li = 0, start = 0
        while (start + lines[li].length < tags[k].index) start += lines[li++].length + 1
        let block
        if (only(lines[li])) {
            let a = li, b = li
            while (a > 0 && only(lines[a - 1])) --a
            while (b < lines.length - 1 && only(lines[b + 1])) ++b
            block = lines.slice(a, b + 1).map(l => l.trim())
        } else {
            const line = lines[li], run = all(line, eicon())
            const gap = i => /^\s*$/.test(line.slice(run[i].index + run[i][0].length, run[i + 1].index))
            let a = run.findIndex(m => m.index === tags[k].index - start), b = a
            while (a > 0 && gap(a - 1)) --a
            while (b < run.length - 1 && gap(b)) ++b
            block = [line.slice(run[a].index, run[b].index + run[b][0].length)]
        }
        const text = block.join("\n")
        return all(text, eicon()).length > 1 ? text : ""
    }
    function menuFor(link) {
        if (link.startsWith("user:") && host?.userMenuFor) host.userMenuFor(nameOf(link), conversation, te)
        else host?.linkMenuFor?.(link, te)
    }
    onLinkActivated: (link) => activate(link)
    Keys.onPressed: (event) => {
        const copy = Colors.copyKey(event)
        if (copy) { copySelection(copy === "bbcode"); event.accepted = true }
    }

    Repeater {
        model: te.spots.length
        EiconImage {
            required property int index
            readonly property var spot: te.spots[index] ?? { x: 0, y: 0, src: "" }
            x: spot.x
            y: spot.y
            width: 50
            height: 50
            source: spot.src
        }
    }

    readonly property string imageName: {
        const p = hover.point.position
        if (!/^(eicon|user):/.test(hoveredLink) || !spots.some(s => p.x >= s.x && p.x < s.x + 50 && p.y >= s.y && p.y < s.y + 50)) return ""
        return decodeURIComponent(hoveredLink.slice(hoveredLink.indexOf(":") + 1))
    }
    property string named: ""
    property bool copied: false
    onImageNameChanged: { named = ""; if (imageName) nameTimer.restart() }
    Timer { id: nameTimer; interval: Desktop.toolTipDelay(); onTriggered: te.named = te.imageName }
    Timer { id: copiedTimer; interval: 1500; onTriggered: te.copied = false }
    // Parent is the pointer: a tooltip that doesn't fit flips around its parent, which was this
    // whole wide text or its zero-size Loader, far from the icon.
    Item { id: tipAt; x: hover.point.position.x; y: hover.point.position.y }
    Loader {
        active: te.named !== "" || te.copied
        sourceComponent: ToolTip {
            visible: true
            parent: tipAt
            // A tooltip closes on a press by default, which would hide "Copied!" at once.
            closePolicy: Popup.NoAutoClose
            x: 12
            y: 18
            text: te.copied ? qsTr("Copied!") : te.named
        }
    }

    onLinkHovered: (link) => host?.linkHover?.(link, te.mapToItem(null, hover.point.position), te)
    Component.onDestruction: if (hoveredLink) host?.linkHover?.("", null, te)
    HoverHandler {
        id: hover
        cursorShape: te.hoveredLink.startsWith("eicon:") ? Qt.DragCopyCursor : te.hoveredLink ? Qt.PointingHandCursor : Qt.IBeamCursor
    }
    TapHandler {
        acceptedButtons: Qt.RightButton
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: (point) => {
            const link = te.linkAt(point.position.x, point.position.y)
            te.menuPoint = point.position
            if (link) te.menuFor(link)
            else if (te.selectionStart !== te.selectionEnd) {
                copyMenu.active = true
                copyMenu.item.openAtPointer()
            }
        }
    }
    Loader {
        id: copyMenu
        active: false
        // Over the window, not inside a popup: a menu opened from inside another one doesn't show.
        sourceComponent: AppMenu {
            parent: Overlay.overlay
            MenuItem { text: qsTr("Copy"); visible: te.hasSource; height: visible ? implicitHeight : 0; onTriggered: te.copySelection(true) }
            MenuItem { text: te.hasSource ? qsTr("Copy without BBCode") : qsTr("Copy"); onTriggered: te.copySelection(false) }
        }
    }
    DragHandler {
        target: null
        enabled: te.selection !== null
        acceptedButtons: Qt.LeftButton
        acceptedModifiers: Qt.NoModifier
        onActiveChanged: active ? te.selection.start(centroid.scenePressPosition, centroid.scenePosition) : te.selection.finish()
        onCentroidChanged: if (active) te.selection.extend(centroid.scenePosition)
    }
    TapHandler {
        enabled: te.selection !== null
        acceptedButtons: Qt.LeftButton
        acceptedModifiers: Qt.NoModifier
        onTapped: te.selection.click()
        onDoubleTapped: (point) => te.selection.word(te, point.scenePosition)
    }
    // A MouseArea: it takes the press from the text, which takes middle and left presses itself
    // (cancelling a handler's grab).
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        cursorShape: hover.cursorShape
        onPressed: (mouse) => mouse.accepted = (mouse.button === Qt.MiddleButton || (mouse.modifiers & Qt.AltModifier) !== 0) && te.linkAt(mouse.x, mouse.y) !== ""
        onClicked: (mouse) => te.host?.linkPin?.(te.linkAt(mouse.x, mouse.y), te)
    }
}
