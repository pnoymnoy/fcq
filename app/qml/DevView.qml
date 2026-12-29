import QtQuick
import fcq
import fcq.native

Item {
    function devHomeEnd() {
        devSteps.steps = [
            () => scrollMessages(Qt.Key_Home), () => console.log("DEVHOMEEND home", messageList.stick, messageList.atEnd()),
            () => scrollMessages(Qt.Key_End), () => {},
            () => console.log("DEVHOMEEND end", messageList.stick, messageList.atEnd()),
        ]
        devSteps.start()
    }
    function devConsole() {
        console.log("DEVCONSOLE", view.kind, toolbar.visible && toolbar.height > 0, counter.visible, counter.text, help())
        toolbar.helpPopup.pick(toolbar.helpPopup.list[0])
        console.log("DEVHELP", JSON.stringify(input.text), input.cursorPosition)
    }
    function devWheel() { console.log("DEVWHEEL", messageList.stick, messageList.atEnd()) }
    function devFollow() {
        console.log("DEVFOLLOW", messageList.stick, messageList.atEnd(), messages.count)
        const n = messages.count
        messageSelection.anchor = { seq: messages.get(n - 3, "seq"), pos: 0 }
        messageSelection.focus = { seq: messages.get(n - 1, "seq"), pos: 5 }
        messageSelection.copy(false)
        console.log("DEVSELECT lines", Clipboard.text().split("\n").length)
        messageSelection.anchor = { seq: messages.get(0, "seq"), pos: 0 }
        messageSelection.copy(false)
        console.log("DEVSELECT all", messageList.itemAtIndex(0) === null, Clipboard.text().split("\n").length >= n)
        devExpandAd()
    }
    function devExpandAd() {
        let row = -1
        for (let i = messages.count - 1; i >= 0 && row < 0; i--)
            if (messageList.itemAtIndex(i)?.clipped) row = i
        if (row < 0) return console.log("DEVAD no long ad in view")
        messageList.itemAtIndex(row).expandRequested()
        messageList.positionViewAtBeginning()
        const gone = messageList.itemAtIndex(row) === null
        messageList.positionViewAtEnd()
        const back = messageList.itemAtIndex(row)
        console.log("DEVAD", gone, back?.expanded, back?.clipped)
    }
    function devByStatus() { view.byStatus = !view.byStatus; client.setMemberView(view.key, memberFilter.text, view.byStatus) }
    function devSpots() {
        const xs = editor.preview.spots.map(s => s.x)
        console.log("DEVSPOTS", xs.join(","), "apart", xs.slice(1).map((x, i) => x - xs[i]).join(",") || "-", "frames", editor.preview.frameSizes())
    }
    property double postSeq: -1
    function devPost(text) { devType(text); view.sendInput(); postSeq = messages.get(messages.count - 1, "seq"); devLast() }
    function devLast() {
        for (let i = messages.count - 1; i >= 0; i--)
            if (messages.get(i, "seq") === postSeq) console.log("DEVLAST", JSON.stringify(messages.get(i, "raw")), messages.get(i, "pending"))
    }
    function devType(text) {
        const at = text.indexOf("^")
        input.text = text.replace("^", "")
        if (at >= 0) input.cursorPosition = at
    }

    function devInput() {
        const tagWidth = () => Math.round(input.positionToRectangle(3).x - input.positionToRectangle(0).x)
        const paste = (draft, clip) => () => {
            devType(draft)
            Clipboard.setText(clip)
            input.forceActiveFocus()
            client.devKey(Qt.Key_V, Qt.ControlModifier)
        }
        const show = (what) => () => console.log("DEVINPUT", what, JSON.stringify(input.text), input.cursorPosition)
        devSteps.steps = [
            () => {
                devType("[b]x[/b] y^")
                const away = tagWidth()
                input.cursorPosition = 4
                const inside = tagWidth()
                devType("[b][/b] y^")
                console.log("DEVINPUT tag", away, inside > 10, tagWidth() > 10)
            },
            paste("[sup]a\nb^ c[/sup]", "http://127.0.0.1:8722/z"), show("link"),
            () => input.undo(), show("undo"),
            paste("[url=^][/url]", "http://127.0.0.1:8722/z"), show("into url"),
            paste("[sub]a^ b[/sub]", "[eicon]x[/eicon]"), show("eicon"),
            () => { devType("[sub]a[/sub][eicon]x^[/eicon][sub] b[/sub]"); input.forceActiveFocus(); client.devKey(Qt.Key_Tab, 0); client.devKey(Qt.Key_Tab, 0) }, show("tab into"),
            () => { devType("[b][eicon]zzq^[/eicon][/b]"); input.forceActiveFocus(); client.devKey(Qt.Key_Tab, 0) }, show("tab"),
            () => client.devKey(Qt.Key_Tab, 0), show("tab again"),
            () => client.devKey(Qt.Key_Backtab, Qt.ShiftModifier), show("backtab"),
            () => client.devKey(Qt.Key_Backtab, Qt.ShiftModifier), show("backtab again"),
            () => { devType("x [eicon]^[/eicon]"); input.forceActiveFocus(); client.devKey(Qt.Key_Backspace, 0) }, show("unpair"),
            () => { devType("[b]y^[/b]"); input.forceActiveFocus(); client.devKey(Qt.Key_Backspace, 0) }, show("backspace in"),
            () => { devType("a\u{1F469}\u200D\u{1F469}\u200D\u{1F467}\u{1F44D}\u{1F3FD}^"); input.forceActiveFocus(); client.devKey(Qt.Key_Backspace, 0) },
            () => console.log("DEVINPUT emoji", input.length, input.cursorPosition),
            () => client.devKey(Qt.Key_Backspace, 0), () => console.log("DEVINPUT emoji again", input.length, input.cursorPosition),
            () => { devType("[b][i]x^"); input.forceActiveFocus(); client.devKey(Qt.Key_Tab, 0) }, show("tab closes"),
            () => client.devKey(Qt.Key_Tab, 0), show("tab closes again"),
            () => input.undo(), show("tab closes undo"),
            () => { devType("[b]x^"); input.forceActiveFocus() }, () => console.log("DEVINPUT offered", JSON.stringify(editor.offered)),
            () => { devType("[b]x[/^"); input.forceActiveFocus() }, () => console.log("DEVINPUT offered partly", JSON.stringify(editor.offered)),
            () => client.devKey(Qt.Key_Tab, 0), show("tab completes"),
            () => { devType("[b]x[i^"); input.forceActiveFocus() }, () => console.log("DEVINPUT offered other", JSON.stringify(editor.offered)),
            () => { devType(""); input.forceActiveFocus(); client.devKey(Qt.Key_D, Qt.ControlModifier); client.devKey(Qt.Key_P, 0) }, show("color p"),
            () => client.devKey(Qt.Key_U, 0), show("color pu"),
            () => { for (const k of [Qt.Key_R, Qt.Key_P, Qt.Key_L]) client.devKey(k, 0) }, show("color purpl"),
            () => client.devKey(Qt.Key_E, 0), show("color purple"),
            () => input.undo(), show("color undo"),
            () => { devType("[sup]a[/sup] b^"); input.forceActiveFocus(); client.devKey(Qt.Key_C, 0); input.cursorPosition = 6 }, show("script"),
            () => input.undo(), show("script undo"),
            () => input.redo(), show("script redo"),
            () => { devType("[b][i]x^[/i][/b]"); input.forceActiveFocus() },
            () => console.log("DEVINPUT dim", editor.preview.dimmedFrom(), "locked", composerSplit.locked,
                               "after", Math.round(input.positionToRectangle(input.length).x - input.positionToRectangle(11).x)),
            () => { devType("[b]x[/b]^ y"); input.forceActiveFocus() },
            () => console.log("DEVINPUT dim text after", editor.preview.dimmedFrom()),
            () => { devType("hi^"); input.forceActiveFocus(); client.devKey(Qt.Key_Return, 0) }, show("send enter"),
            () => { devType("hi^"); input.forceActiveFocus(); client.devKey(Qt.Key_Return, Qt.ControlModifier) }, show("send ctrl"),
        ]
        devSteps.start()
    }
    Spell { id: devSpell }
    function devSpellCheck() {
        if (!Desktop.spellSupported()) return console.log("DEVSPELL unsupported")
        const format = Array.from(editor.preview.data).find(o => typeof o?.misspelling === "function")
        const marked = () => {
            const words = []
            for (let i = 0; i < input.length; ++i) {
                const m = format.misspelling(i)
                if (m.word && !words.includes(m.word)) words.push(m.word)
            }
            return JSON.stringify(words)
        }
        devSteps.steps = [
            () => devType("I sea teh wrld, [b]sup[/b] [eicon]zzqx[/eicon] [user]Zzqy Qqz[/user] [session=Qqzz room]ADH-zq1[/session] https://zzqz.example/qqq^"),
            () => console.log("DEVSPELL", marked()),
            () => devType("/status teh wrld^"), () => console.log("DEVSPELL command", marked()),
            () => devType("/me teh wrld^"), () => console.log("DEVSPELL me", marked()),
            () => console.log("DEVSPELL fixes", devSpell.suggestions("teh").includes("the")),
            () => { const m = format.misspelling(5); format.replace(m.start, m.end, "the") }, () => console.log("DEVSPELL replaced", JSON.stringify(input.text)),
            () => { devSpell.ignore("wrld"); format.refresh() }, () => console.log("DEVSPELL ignored", marked()),
        ]
        devSteps.start()
    }
    function devLinkPoint(url) {
        for (let i = messageList.count - 1; i >= 0; --i) {
            const line = messageList.itemAtIndex(i)
            if (!line || !line.raw.includes(url)) continue
            const te = line.textItem
            for (let y = 2; y < te.height; y += 4)
                for (let x = 2; x < te.width; x += 4)
                    if (te.linkAt(x, y) === url) return te.mapToItem(null, x + 2, y)
        }
        console.log("DEVPIN no link")
        return Qt.point(0, 0)
    }
    function devHover(url) {
        const mouse = (dx) => () => { const p = devLinkPoint(url); client.devMouse(0, p.x + dx, p.y) }
        devSteps.steps = [mouse(0), mouse(1)]
        devSteps.start()
    }
    function devPin(url, done) {
        const mouse = (what, dx) => () => { const p = devLinkPoint(url); client.devMouse(what, p.x + dx, p.y) }
        const away = input.mapToItem(null, 10, 10)
        devSteps.steps = [
            mouse(0, 0), mouse(0, 1), () => {}, mouse(8, 1), mouse(9, 1),
            () => client.devMouse(0, away.x, away.y), () => client.devMouse(0, away.x + 5, away.y), () => {}, done,
        ]
        devSteps.start()
    }
    Timer {
        id: devSteps
        property var steps: []
        interval: 300
        repeat: true
        onTriggered: { devMain.item.lastStep = Date.now(); steps.length ? steps.shift()() : stop() }
    }


    function devFrames(key) {
        const w = view.Window.window
        let n = 0
        const f = () => {
            console.log("DEVFRAME", n, view.key, messageList.atEnd(), "first row drawn", messageList.itemAtIndex(0) !== null)
            if (++n >= 4) w.frameSwapped.disconnect(f)
        }
        w.frameSwapped.connect(f)
        client.select(key)
    }

    function devSwitch() {
        console.log("DEVSWITCH", view.key, JSON.stringify(input.text), messageList.model === messages && messages.count > 0, messageList.atEnd())
    }

    function devSnippets(cycle) {
        const sn = toolbar.snippetDialog()
        if (cycle) {
            const count = () => JSON.parse(client.snippets()).length
            const base = count()
            sn.openNow("cycle")
            sn.commit(sn.groups[0], sn.groups[0].count - 1, "cycle", false)
            console.log("DEVSNIPPETS added", count() - base)
            sn.remove(sn.groups[0], sn.groups[0].count - 1)
            console.log("DEVSNIPPETS deleted", count() - base)
            return
        }
        if (JSON.parse(client.snippets()).length === 0) {
            client.saveSnippet(false, -1, "[eicon]wave[/eicon][eicon]dance[/eicon][eicon]spin[/eicon]\n[eicon]spin[/eicon][eicon]wave[/eicon][eicon]dance[/eicon]", false)
            client.saveSnippet(false, -1, "[b]Hello[/b] there [color=red]friend[/color]", true)
        }
        sn.openNow("[b]x[/b]")
    }
    function devSnippetMove() {
        const sn = toolbar.snippetDialog()
        client.saveSnippet(false, -1, "mine", false)
        client.saveSnippet(true, -1, "shared", true)
        sn.openNow("draft")
        sn.commit(sn.groups[1], 0, "shared", false)
        const own = []
        for (let i = 0; i < sn.groups[0].count; ++i) own.push(sn.groups[0].get(i).text)
        sn.remove(sn.groups[0], 1)
        console.log("DEVSNIPPETMOVE", own.join(","), "left", JSON.parse(client.snippets()).map(s => s.text).join(","))
    }
    function help() { toolbar.activate({ tag: "help" }, toolbar); return toolbar.helpPopup.list.length }
}
