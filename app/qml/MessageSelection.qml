import QtQuick
import fcq

QtObject {
    id: sel
    required property ListView list
    /// A MessageLine for messages not in view: copying renders them with it. It's given every role
    /// of `list`'s model (the ones it doesn't show as plain properties).
    required property Component line
    property var anchor: null
    property var focus: null
    property int revision: 0
    readonly property bool active: anchor !== null && focus !== null && (anchor.seq !== focus.seq || anchor.pos !== focus.pos)
    readonly property var bounds: revision >= 0 && active ? ordered() : null

    // Rows move as messages arrive and fall off, so the ends are kept by message.
    property Connections rows: Connections {
        target: sel.list.model
        function onRowsInserted() { ++sel.revision }
        function onRowsRemoved() { ++sel.revision }
        function onModelReset() { sel.clear() }
    }

    function rowOf(seq) {
        for (let i = 0; i < list.count; ++i)
            if (list.model.get(i, "seq") === seq) return i
        return -1
    }
    function ordered() {
        const a = { row: rowOf(anchor.seq), pos: anchor.pos }, f = { row: rowOf(focus.seq), pos: focus.pos }
        if (a.row < 0 || f.row < 0) return null
        return a.row < f.row || (a.row === f.row && a.pos <= f.pos) ? [a, f] : [f, a]
    }
    function rangeOf(row) {
        const b = bounds
        if (!b || row < b[0].row || row > b[1].row) return null
        return [row === b[0].row ? b[0].pos : 0, row === b[1].row ? b[1].pos : -1]
    }

    function hit(scenePos) {
        const p = list.mapFromItem(null, scenePos.x, scenePos.y)
        const row = list.indexAt(list.contentX + 1, list.contentY + Math.max(0, Math.min(list.height - 1, p.y)))
        const item = row >= 0 ? list.itemAtIndex(row) : null
        if (!item) return null
        const q = item.textItem.mapFromItem(null, scenePos.x, scenePos.y)
        return { seq: item.seq, pos: item.textItem.positionAt(q.x, q.y) }
    }

    property point pointer
    property bool dragging: false
    function start(pressPos, scenePos) {
        anchor = hit(pressPos)
        focus = anchor
        dragging = true
        list.forceActiveFocus()
        extend(scenePos)
    }
    function extend(scenePos) {
        pointer = scenePos
        const h = hit(scenePos)
        if (h) {
            focus = h
            ++revision
        }
    }
    function finish() { dragging = false }
    function clear() {
        if (anchor === null) return
        anchor = focus = null
        ++revision
    }
    function click() {
        clear()
        list.forceActiveFocus()
    }
    function word(text, scenePos) {
        const h = hit(scenePos)
        if (!h) return
        const q = text.mapFromItem(null, scenePos.x, scenePos.y)
        text.cursorPosition = text.positionAt(q.x, q.y)
        text.selectWord()
        anchor = { seq: h.seq, pos: text.selectionStart }
        focus = { seq: h.seq, pos: text.selectionEnd }
        ++revision
        list.forceActiveFocus()
    }
    // Dragging past the edge counts as the user's scrolling: ConversationView stops following.
    property Timer edgeScroll: Timer {
        interval: 30
        repeat: true
        running: sel.dragging
        onTriggered: {
            const l = sel.list, y = l.mapFromItem(null, sel.pointer.x, sel.pointer.y).y
            const by = y < 0 ? Math.max(y, -40) : y > l.height ? Math.min(y - l.height, 40) : 0
            if (by === 0) return
            if (l.userScrolled !== undefined) l.userScrolled = Date.now()
            Colors.scrollTo(l, l.contentY + by)
            sel.extend(sel.pointer)
        }
    }

    function copy(asSource) {
        const b = bounds
        if (!b) return
        const lines = []
        for (let r = b[0].row; r <= b[1].row; ++r)
            lines.push(textOf(r, r === b[0].row ? b[0].pos : 0, r === b[1].row ? b[1].pos : -1, asSource))
        Clipboard.setText(lines.join("\n"))
    }
    function textOf(row, from, to, asSource) {
        let item = list.itemAtIndex(row), made = null
        if (!item) {
            const data = { index: row }
            for (const role of list.model.roles) data[role] = list.model.get(row, role)
            item = made = line.createObject(null, data)
        }
        try {
            const t = item.textItem, end = to < 0 ? t.length : to
            return asSource && t.hasSource ? t.sourceOf(from, end)
                : t.getText(from, end).replace(/[\uFAFF\uFFFC\uFEFF]/g, "").replace(/[\u2028\u2029]/g, "\n")
        } finally {
            made?.destroy()
        }
    }
}
