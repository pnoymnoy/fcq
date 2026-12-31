import QtQuick
import fcq
import QtQuick.Controls

// `--dev-open "step|step|..."`: steps run one after another, each `--dev-at <ms>` (4 s) after
// connecting (again after a relog). `--dev-mouse "0,x,y;wait;..."`: mouse steps (fcq_dev_mouse
// codes) 300 ms apart.
Item {
    id: devPage
    readonly property var args: Qt.application.arguments
    property bool exportWatched: false
    readonly property var cv: conversationView.dev
    readonly property string mock: "http://127.0.0.1:8722/media/"

    Timer {
        readonly property int at: args.indexOf("--dev-mouse")
        property var steps: at > 0 ? args[at + 1].split(";") : []
        running: steps.length > 0 && client.phase === "connected"
        interval: 300
        repeat: true
        onTriggered: {
            const step = steps[0]
            steps = steps.slice(1)
            devMain.item.stepDone()
            if (step === "wait") return
            const [what, x, y] = step.split(",").map(Number)
            client.devMouse(what, x, y)
        }
    }
    function devFind(item, name) {
        if (!item) return null
        if (item.objectName === name) return item
        let children = Array.from(item.data ?? [])
        // A popup (every dialog) keeps its items under its contentItem, not `data`.
        if (item.contentItem && !children.includes(item.contentItem)) children.push(item.contentItem)
        for (const c of children) {
            const f = devFind(c, name)
            if (f) return f
        }
        return null
    }
    function devWalk(item, test, out) {
        out = out ?? []
        if (!item) return out
        if (test(item)) out.push(item)
        const kids = Array.from(item.data ?? [])
        if (item.contentItem && !kids.includes(item.contentItem)) kids.push(item.contentItem)
        if (item.contentItem?.children) kids.push(...Array.from(item.contentItem.children))
        for (const c of kids) if (c !== item) devWalk(c, test, out)
        return out
    }
    function devPress(what) {
        const tab = (i) => i.activeFocusOnTab === true && i.Accessible.role === Accessible.Button && i.Accessible.name !== ""
        if (what === "eicontile") {
            const grid = devFind(eiconPicker.get(), "eiconGrid")
            const names = grid.model.find(r => r.names).names
            const want = names[1] ?? names[0]
            eiconPicker.get().insert = (name) => console.log("DEVKEYS eicon picked", name === want)
            devFind(eiconPicker.get(), "eiconSearch").forceActiveFocus()
            for (let i = 0; i < 4 && !grid.activeFocus; ++i) client.devKey(Qt.Key_Tab, 0)
            console.log("DEVKEYS eicon grid", grid.activeFocus, grid.Accessible.name !== undefined)
            client.devKey(Qt.Key_Right, 0)
            client.devKey(Qt.Key_Return, 0)
        } else if (what === "swatchopen") {
            const bar = devWalk(page, i => i.colorList !== undefined)[0]
            bar.activate({ tag: "color" }, bar)
        } else if (what === "swatchkey") {
            const bar = devWalk(page, i => i.colorList !== undefined)[0]
            const sw = devWalk(bar, i => tab(i) && i.Accessible.name === "red")[0]
            sw.forceActiveFocus()
            console.log("DEVKEYS swatch", sw.activeFocus)
            client.devKey(Qt.Key_Space, 0)
            console.log("DEVKEYS swatch text", bar.target.text)
        }
    }
    Component { id: devBrowser; LogBrowser {} }
    function devFixLogs() {
        const b = devBrowser.createObject(page, { character: client.character })
        b.refresh()
        b.noticeChanged.connect(() => console.log("DEVFIX", b.notice))
        b.errorChanged.connect(() => console.log("DEVFIX", b.error))
        console.log("DEVFIX folder", b.folder)
        b.fixLogs()
        b.character = "Other"
        b.fixLogs()
    }
    Timer {
        id: devTransferWatch
        interval: 300
        repeat: true
        onTriggered: {
            const t = devFind(settingsDialog.get().contentItem, "transfer")
            if (!t?.done) return
            stop()
            console.log("DEVTRANSFER", t.status.text.replace(/\n+/g, " | "))
        }
    }
    Timer {
        readonly property int at: args.indexOf("--dev-open")
        readonly property int delay: args.indexOf("--dev-at")
        property var steps: at > 0 ? args[at + 1].split("|") : []
        property bool started: false
        running: steps.length > 0 && (started || client.phase === "connected")
        repeat: true
        interval: delay > 0 ? parseInt(args[delay + 1]) : 4000
        onTriggered: {
            started = true
            const what = steps[0]
            steps = steps.slice(1)
            devMain.item.stepDone()
            if (what === "settings") settingsDialog.open()
            else if (what === "settingproblems") { client.setSetting("proxy_address", "nonsense"); console.log("DEVPROBLEMS", client.settingProblem("proxy_address", "nonsense"), client.settingProblem("proxy_address", "localhost:1080"), client.settingProblem("log_export_dir", "rel/dir"), "saved=[" + client.globalSettings.proxy_address + "]") }
            else if (what === "restart") devRestart.start()
            else if (what.startsWith("dialog:")) devDialog(what.slice(7))
            else if (what === "convdefault") {
                const d = conversationSettings.get()
                d.openFor(client.selected, client.selected)
                d.scope = 0; d.set("notify", "true")
                d.scope = 1; d.set("notify", "default")
            }
            else if (what === "supersede") for (const u of ["hang/a", "hang/b"]) client.previewResolve("http://127.0.0.1:8722/" + u, false, 0)
            else if (what === "supersede2") {
                const t0 = Date.now()
                client.previewResolved.connect(link => { if (link.endsWith("wide.png")) console.log("DEVSUPERSEDE", Date.now() - t0 < 5000) })
                client.previewResolve("http://127.0.0.1:8722/media/wide.png", false, 0)
            }
            else if (what === "convshow") { const d = conversationSettings.get(); d.reload(); console.log("DEVCONVDEFAULT", JSON.stringify(d.current.overridden), d.current.mine.notify) }
            else if (what === "members") console.log("DEVMEMBERS", client.devMembersMatch(client.selected), conversationView.members?.count ?? -1)
            else if (what === "bystatus") cv.devByStatus()
            else if (what === "hiddencheck") { const l = devFind(settingsDialog.get(), "hiddenUsers"); console.log("DEVHIDDEN", l.count, "made", l.contentItem.children.filter(c => c.who !== undefined).length < 60) }
            else if (what === "timer") console.log("DEVTIMER", client.ownStatusResetAt > 0)
            else if (what.startsWith("setstatus:")) { const a = what.split(":"); client.setStatus(a[1], a[2], parseInt(a[3])); console.log("DEVTIMER", client.ownStatusResetAt > 0) }
            else if (what === "hiddencols") { const l = devFind(settingsDialog.get(), "hiddenUsers"); console.log("DEVHIDDENCOLS", l.columns, new Set(l.contentItem.children.filter(c => c.who !== undefined).map(c => Math.round(c.x))).size) }
            else if (what === "hiddenx") devFind(settingsDialog.get().contentItem, "unhide").clicked()
            else if (what === "unhideall") { devFind(settingsDialog.get().contentItem, "unhideAll").clicked(); const d = devFind(settingsDialog.get(), "unhideall"); console.log("DEVUNHIDEALL", d?.opened); d?.accept() }
            else if (what === "settingscheck") console.log("DEVSETTINGSMODAL", settingsDialog.get().contentItem.Window.window?.modality, settingsDialog.get().contentItem.Window.window === page.Window.window)
            else if (what.startsWith("settings:")) { const p = what.slice(9); settingsDialog.get().scope = p.startsWith("@") ? 1 : 0; settingsDialog.get().page = p.replace("@", ""); settingsDialog.open(); console.log("DEVSETTINGS", settingsDialog.get().page, settingsDialog.get().shown.length, "grayed:" + settingsDialog.get().shown.filter(s => !settingsDialog.get().usable(s.key)).map(s => s.key)) }
            else if (what.startsWith("click:")) devFind(settingsDialog.get().contentItem, what.slice(6)).clicked()
            else if (what.startsWith("accept:")) devFind(settingsDialog.get().contentItem, what.slice(7)).accept()
            else if (what.startsWith("text:")) console.log("DEVTEXT", devFind(settingsDialog.get().contentItem, what.slice(5)).text)
            else if (what.startsWith("windowinfo:")) {
                const d = devFind(settingsDialog.get().contentItem, what.slice(11)), w = d.contentItem.Window.window, s = settingsDialog.get().contentItem.Window.window
                console.log("DEVWIN dialog window is Settings':", w === s, "parent is Settings:", w?.transientParent === s, "parent is main:", w?.transientParent === page.Window.window, "modality:", w?.modality, "Settings modality:", s?.modality, "dialog modal:", d.modal)
            }
            else if (what.startsWith("plan:")) console.log("DEVPLAN", devFind(settingsDialog.get().contentItem, what.slice(5)).plan())
            else if (what === "logsactions") console.log("DEVLOGS", devFind(settingsDialog.get().contentItem, "logPlace").text, "|",
                ["copyToStore", "importFromFChat", "exportToFChat", "useFolderAgain"].filter(n => devFind(settingsDialog.get().contentItem, n).visible).join(","))
            else if (what === "fixlogs") devFixLogs()
            else if (what === "watchtransfer") devTransferWatch.start()
            else if (what.startsWith("look:")) { devLook.steps = what.slice(5).split(","); devLook.start() }
            else if (what === "menupin") devMenuPin(mock + "pic.png")
            else if (what === "menureopen") devMenuReopen()
            else if (what.startsWith("sharedmenu:")) {
                userMenuFor(what.slice(11), client.selected)
                const item = devFind(userMenuItem.item.contentItem, "sharedChannelsItem")
                console.log("DEVSHAREDITEM", item.visible, item.enabled)
                if (item.enabled) { item.triggered(); userMenuItem.close() }
                const d = sharedChannels.item
                console.log("DEVSHARED", d?.opened ?? false, d?.channels.length ?? 0)
            }
            else if (what === "stillhover") devStillHover(mock + "pic.png")
            else if (what === "pin") cv.devPin(mock + "pic.png", () => console.log("DEVPIN", preview.shown, preview.pinned))
            else if (what.startsWith("animcycle:")) devAnimCycle(what.slice(10))
            else if (what === "bigimage") devBigImage.source = "https://static.f-list.net/images/huge.png"
            else if (what === "hoverlink") cv.devHover(mock + "pic.png")
            else if (what === "shownpreview") console.log("DEVSHOWN", preview.shown)
            else if (what === "readypreview") console.log("DEVREADY", preview.ready, preview.mode)
            else if (what.startsWith("pinmedia:")) preview.togglePin(mock + what.slice(9))
            else if (what.startsWith("winpreview:")) devWinPreview(what.slice(11))
            else if (what.startsWith("chan:")) client.openChannel(what.slice(5))
            else if (what === "homeend") cv.devHomeEnd()
            else if (what === "wheelcheck") cv.devWheel()
            else if (what === "follow") { client.openChannel("frontpage"); devFollowCheck.start() }
            else if (what === "snippetedit" || what === "snippetcycle") cv.devSnippets(what === "snippetcycle")
            else if (what === "snippetmove") cv.devSnippetMove()
            else if (what === "input") cv.devInput()
            else if (what === "spell") cv.devSpellCheck()
            else if (what === "draftcheck") cv.devSwitch()
            else if (what.startsWith("posts:")) {
                client.openPrivate("Bestie")
                for (let i = 1; i <= Number(what.slice(6)); ++i) client.send("@bestie", "post " + i, false)
            }
            else if (what === "quit") Qt.quit()
            else if (what.startsWith("typequit:")) { cv.devType(what.slice(9)); Qt.quit() }
            else if (what === "console") client.select("_")
            else if (what === "consolecheck") cv.devConsole()
            else if (what === "updatecheck") console.log("DEVUPDATE", JSON.stringify(page.Window.window.newRelease))
            else if (what === "watchwindow") {
                const w = page.Window.window
                const tell = () => console.log("DEVVISIBILITY", w.visibility, "active", w.active)
                w.visibilityChanged.connect(tell)
                w.activeChanged.connect(tell)
            }
            else if (what === "minimize") page.Window.window.showMinimized()
            else if (what === "maximize") page.Window.window.showMaximized()
            else if (what === "switch") devSwitch.start()
            else if (what.startsWith("frames:")) cv.devFrames(what.slice(7))
            else if (what === "relog") { const c = client.character; console.log("DEVRELOG", c); client.disconnect(); client.connectAs(c) }
            else if (what.startsWith("relog:")) { devRelogCheck(); client.disconnect(); client.connectAs(what.slice(6)) }
            else if (what === "relogcheck") devRelogCheck()
            else if (what.startsWith("campaign:")) {
                client.setAds(JSON.stringify([{ content: "Dev ad", tags: [], disabled: false }]))
                client.startAds(JSON.stringify({ tags: ["default"], channels: [what.slice(9)], random: false, minutes: 60 }))
                devRows()
            }
            else if (what.startsWith("ads:")) devAds(what.slice(4))
            else if (what === "rows") devRows()
            else if (what === "consoletext") {
                const m = models(client.selected, conversationModels.count).messages
                console.log("DEVCONSOLETEXT", Array.from({ length: m.count }, (_, i) => JSON.stringify(m.get(i, "raw"))).join(" | "))
            }
            else if (what === "ranks") {
                const m = models(client.selected, conversationModels.count).messages, seen = {}
                for (let i = 0; i < m.count; ++i) if (m.get(i, "rank")) seen[m.get(i, "sender") + ":" + m.get(i, "rank")] = true
                console.log("DEVRANKS", Object.keys(seen).sort().join(","))
            }
            else if (what.startsWith("profile:")) page.openProfile(what.slice(8))
            else if (what.startsWith("memo:")) console.log("DEVMEMO", client.cachedMemo(what.slice(5)) || "none")
            else if (what === "closeprofile") profileScreen.close()
            else if (what === "profilecheck") console.log("DEVPROFILE", String(profileScreen).replace(/_QMLTYPE_\d+/, ""), profileScreen.chatPage.client.character, profileScreen.visible)
            else if (what === "eicons") { page.pickEicon((name) => console.log("picked", name)); console.log("DEVEICONS", eiconPicker.get().visible, eiconPicker.get().popupType === Popup.Item ? "over" : "window", eiconPicker.get().rows.length > 0) }
            else if (what.startsWith("eiconpick:")) { eiconPicker.get().pick(what.slice(10), false); page.pickEicon(() => {}); console.log("DEVEICONS recent", client.recentEicons().join(",")) }
            else if (what === "eicontile" || what === "swatchopen" || what === "swatchkey") devPress(what)
            else if (what.startsWith("adlog:")) page.showAdLog(what.slice(6))
            else if (what === "clockcheck") console.log("DEVCLOCK", Colors.clock(new Date(2020, 0, 1, 15, 5).getTime() / 1000))
            else if (what.startsWith("clock:")) { client.setSetting("clock", what.slice(6)); Qt.callLater(() => console.log("DEVCLOCK", Colors.clock(new Date(2020, 0, 1, 15, 5).getTime() / 1000))) }
            else if (what === "adlogclose") adLog.close()
            else if (what === "adlogsize") console.log("DEVADLOG", Math.round(adLog.get().width), Math.round(adLog.get().height), client.dialogSize("adlog"))
            else if (what.startsWith("status:")) { statusDialog.openNow(); statusDialog.get().messageBox.text = what.slice(7); statusDialog.get().messageBox.input.cursorPosition = 0 }
            else if (what === "logs") page.logsRequested(client.conversationInfo(client.selected).logKey)
            else if (what.startsWith("logsearch:")) devFind(logs.view.item, "logSearch").text = what.slice(10)
            else if (what === "logsall") devFind(logs.view.item, "logBrowser").scope = 2
            else if (what.startsWith("logsscope:")) devFind(logs.view.item, "logBrowser").scope = Number(what.slice(10))
            else if (what.startsWith("logstype:")) {
                const list = devFind(logs.view.item, what.slice(9, 13) === "conv" ? "convList" : "dayList")
                list.forceActiveFocus()
                for (const c of what.slice(14)) client.devKey(c.toUpperCase().charCodeAt(0), 0)
            }
            else if (what === "logsconvs") {
                const convs = devFind(logs.view.item, "convList").model
                const row = (i) => convs.get(i, "name") + (convs.get(i, "hits") >= 0 ? ":" + convs.get(i, "hits") : "")
                console.log("DEVLOGCONVS", devFind(logs.view.item, "logBrowser").character, convs.count + ":", Array.from({ length: convs.count }, (_, i) => row(i)).join(" | "))
            }
            else if (what === "logstate") {
                const b = devFind(logs.view.item, "logBrowser"), list = devFind(logs.view.item, "logList")
                const top = list.indexAt(0, list.contentY + 40)
                let marked = "-", at = "-"
                for (let i = 0; i < list.count && marked === "-"; ++i)
                    if (list.model.get(i, "highlight")) {
                        marked = JSON.stringify(list.model.get(i, "raw"))
                        const item = list.itemAtIndex(i)
                        if (item) at = Math.round((item.y + item.height / 2 - list.contentY) / list.height * 100)
                        if (Math.abs(at - 50) <= 15) at = "middle"
                    }
                console.log("DEVLOGSTATE", b.found, b.searching, b.reading, b.conversation, list.count, list.count ? JSON.stringify(list.model.get(0, "raw")) : "-",
                            "top", top >= 0 ? JSON.stringify(list.model.get(top, "raw")) : "-", "marked", marked, "at", at, "all", b.allDays, "row", b.dayIndex)
            }
            else if (what === "lognames") {
                const m = devFind(logs.view.item, "logList").model, seen = {}
                for (let i = 0; i < m.count; ++i) seen[m.get(i, "sender")] = m.get(i, "nameColor")
                console.log("DEVLOGNAMES", Object.keys(seen).sort().map(k => k + "=" + seen[k]).join(" "))
            }
            else if (what === "rowbuttons") {
                let i = 0
                while (i < sidebarList.count && sidebarList.itemAtIndex(i)?.kind === "console") ++i
                const row = sidebarList.itemAtIndex(i), move = (m, item, x, y) => { const p = item.mapToItem(null, x, y); client.devMouse(m, p.x, p.y) }
                move(0, row, row.width / 4, row.height / 2)
                const pin = devFind(row, "pin")
                for (const m of [0, 1, 3]) move(m, pin, pin.width / 2, pin.height / 2)
                console.log("DEVROWBUTTONS", pin.checked)
                move(0, conversationView, conversationView.width / 2, conversationView.height / 2)
            }
            else if (what === "logname") {
                const l = devFind(logs.view.item, "logList")
                let i = 0
                while (i < l.count && !(l.itemAtIndex(i)?.sender && l.itemAtIndex(i).y >= l.contentY)) ++i
                const line = l.itemAtIndex(i), body = Array.from(line.children).find(c => c.positionToRectangle)
                const r = body.positionToRectangle(body.getText(0, body.length).indexOf(line.sender) + (line.sender.length >> 1))
                const p = body.mapToItem(null, r.x + 1, r.y + r.height / 2)
                console.log("DEVLOGNAME", line.sender, Math.round(p.x), Math.round(p.y))
                for (const m of [0, 1, 3]) client.devMouse(m, p.x, p.y)
            }
            else if (what.startsWith("logsgoto:")) devFind(logs.view.item, "logBrowser").goTo(Number(what.slice(9)))
            else if (what === "logsback") devFind(logs.view.item, "logBrowser").showResults()
            else if (what.startsWith("logsopen:")) devFind(logs.view.item, "logBrowser").openConversation(what.slice(9))
            else if (what.startsWith("logssort:")) devFind(logs.view.item, "logBrowser").sort = Number(what.slice(9))
            else if (what === "logstop") devFind(logs.view.item, "logList").positionViewAtBeginning()
            else if (what.startsWith("logsdayrow:")) devFind(logs.view.item, "logBrowser").openDay(devFind(logs.view.item, "dayList").model.get(Number(what.slice(11)), "day"))
            else if (what.startsWith("logsask:")) {
                logs.view.item.startExport(what.slice(8))
                const f = (n) => devFind(logs.view.item, n)
                console.log("DEVFORMAT", "fcq", f("formatFcq").checked, "f30", f("formatF30").checked, "txt", f("formatTxt").checked)
                f("exportFormat").close()
            }
            else if (what.startsWith("logsexport:") || what.startsWith("logscancel:")) {
                const b = devFind(logs.view.item, "logBrowser")
                if (!devPage.exportWatched) {
                    devPage.exportWatched = true
                    b.exportingChanged.connect(() => { if (!b.exporting) console.log("DEVEXPORTED", b.notice, "|", b.error) })
                    b.progressChanged.connect(() => { if (b.progress) console.log("DEVPROGRESS", b.progress) })
                }
                const [, scope, format] = what.startsWith("logscancel:") ? ["", what.slice(11), "fcq"] : what.split(":")
                b.exportLogs(scope, format, client.exportDirectory())
                if (what.startsWith("logscancel:")) b.cancelExport()
            }
            else if (what === "logdays") {
                const days = devFind(logs.view.item, "dayList").model
                const short = (i) => (i === 0 ? days.get(i, "label") : days.get(i, "label").slice(8, 10)) + (days.get(i, "hits") >= 0 ? ":" + days.get(i, "hits") : "")
                console.log("DEVLOGDAYS", Array.from({ length: days.count }, (_, i) => short(i)).join(" "))
            }
            else if (what.startsWith("type:")) cv.devType(what.slice(5))
            else if (what === "spots") cv.devSpots()
            else if (what.startsWith("post:")) cv.devPost(what.slice(5))
            else if (what === "last") cv.devLast()
            else if (what === "logoutbutton") devAccountItem("logOut").triggered()
            else if (what === "account") {
                devFind(page, "accountButton").clicked()
                const m = accountMenuItem.item, texts = []
                for (let i = 0; i < m.count; ++i) if (m.itemAt(i)?.text) texts.push(m.itemAt(i).text)
                console.log("DEVACCOUNT", m.opened || m.visible, texts.join(",").replace(/\u2026/g, "..."))
                m.close()
            }
            else if (what === "newtab") {
                const bar = page.Window.window.header, plus = devFind(bar, "newTab"), fits = plus.x + plus.width <= bar.width && bar.contentWidth <= bar.availableWidth
                plus.clicked()
                console.log("DEVNEWTAB", bar.count, bar.currentIndex, "fitted", fits, "still there", plus.visible)
            }
            else if (what === "postingicon") console.log("DEVPOSTINGICON", devFind(page, "postingAds").visible)
            else if (what === "charlist") { const p = page.parent.children[1], l = devFind(p, "characterList"); console.log("DEVCHARS", p.names.join(","), "at", l.currentIndex, "focus", l.activeFocus) }
            else if (what.startsWith("chartaken:")) page.parent.children[1].taken = [what.slice(10)]
            else if (what === "touchsettings") client.setSetting("window_maximized", client.globalSettings.window_maximized !== true)
            else if (what === "disconnect") client.disconnect()
            else if (what.startsWith("hover:")) {
                const n = what.slice(6), b = devFind(n === "newTab" ? page.Window.window.header : page.parent, n), p = b.mapToItem(null, b.width / 2, b.height / 2)
                client.devMouse(0, p.x, p.y)
                client.devMouse(0, p.x + 1, p.y)
                console.log("DEVHOVER", n, b.hovered)
            }
            else if (what === "disconnect0") { if (page.parent.parent.index === 0) client.disconnect() }
            else if (what === "charnow") console.log("DEVCHARNOW", client.character, client.phase)
            else if (what === "converror") console.log("DEVCONVERROR", client.phase, client.conversationInfo(client.selected).error)
            else if (what === "loginsettings") {
                devFind(page.parent.children[1], "settingsButton").clicked()
                console.log("DEVLOGINSETTINGS", settingsDialog.item?.visible ?? false)
            }
            else if (what === "rememberpassword") {
                const box = devFind(page.parent.children[0], "remember")
                console.log("DEVREMEMBER", box.checked)
                box.toggle()
                box.toggled()
            }
            else if (what.startsWith("key:")) { const [key, mods] = what.slice(4).split(":").map(Number); client.devKey(key, mods || 0) }
            else if (what === "focustext") console.log("DEVFOCUS", JSON.stringify(page.Window.window?.activeFocusItem?.text))
        }
    }

    function devRows() {
        const rows = []
        for (let i = 0; i < conversations.count; ++i) rows.push(conversations.get(i, "key") + (conversations.get(i, "awaiting") ? " awaiting" : "") + (conversations.get(i, "campaign") ? " campaign" : ""))
        console.log("DEVROWS", rows.join(","), "ads", runningCampaigns, "unread", client.unread)
    }

    function devRelogCheck() {
        let n = 0
        for (let i = 0; i < conversationModels.count; ++i) if (conversationModels.objectAt(i).kind === "channel") ++n
        console.log("DEVRELOG", client.character, n)
    }
    Timer {
        id: devRestart
        property int step: 0
        interval: 500
        repeat: true
        onTriggered: {
            if (step === 0) settingsDialog.open()
            else if (step === 1) {
                client.setSetting("separate_windows", true)
                client.setSetting("image_cache_mb", 500)
                console.log("DEVRESTART started with", client.startupSettings.separate_windows, "cache", client.startupSettings.image_cache_mb, "pending", client.pendingRestart() || "none")
            } else {
                settingsDialog.close()
                stop()
            }
            ++step
        }
    }
    function devWinPreview(where) {
        const from = where === "main" ? page : profileScreen.content
        if (where !== "check") linkHover(mock + "pic.png", null, from)
        devWinPreviewWait.from = from
        devWinPreviewWait.restart()
    }
    Timer {
        id: devWinPreviewWait
        property var from: null
        interval: 1500
        onTriggered: console.log("DEVWINPREVIEW", preview.shown, preview.mode !== "", preview.parent.Window.window === from?.Window.window, preview.parent.Window.window === page.Window.window)
    }
    function devAnimCycle(n) {
        const url = mock + "e0.gif"
        const slow = mock + "slow.gif"
        const steps = []
        for (let i = 0; i < (Number(n) || 0); i++)
            steps.push(() => preview.togglePin(slow), () => {}, () => preview.hide())
        // A still picture first: after its one frame every later animation stayed still.
        if (n === "still")
            steps.push(() => preview.togglePin(mock + "pic.png"), () => {}, () => {}, () => {}, () => {}, () => {}, () => {}, () => {}, () => preview.hide())
        steps.push(() => preview.togglePin(url), () => {}, () => {}, () => {},
                   () => { devAnimSteps.frame = preview.frame }, () => {},
                   () => console.log("DEVANIM", preview.animState(), "advancing", preview.frame !== devAnimSteps.frame))
        devAnimSteps.steps = steps
        devAnimSteps.start()
    }
    Image {
        id: devBigImage
        visible: false
        onStatusChanged: if (status === Image.Error || status === Image.Ready) console.log("DEVBIGIMAGE", status === Image.Error ? "error" : "ready")
    }
    Timer {
        id: devAnimSteps
        property int frame: -1
        property var steps: []
        interval: 150
        repeat: true
        onTriggered: steps.length ? steps.shift()() : stop()
    }
    function devAll(item, name, out) {
        if (item.objectName === name) out.push(item)
        for (const c of Array.from(item.data ?? []).concat(item.contentItem && !Array.from(item.data ?? []).includes(item.contentItem) ? [item.contentItem] : [])) devAll(c, name, out)
        return out
    }
    function devAccountItem(name) {
        const m = accountMenuItem.get()
        for (let i = 0; i < m.count; ++i) if (m.itemAt(i)?.objectName === name) return m.itemAt(i)
        return null
    }
    function devAds(what) {
        const d = postAds.item
        if (what === "button") devAccountItem("ads").triggered()
        else if (what === "strip") devFind(conversationView, "adsstriptap").tapped(null, 0)
        else if (what === "stop" || what === "renew") { d.refresh(); devFind(d, "row" + what).clicked() }
        else if (what === "stopall") { d.refresh(); devFind(d, "stopall").clicked() }
        else if (what === "state") {
            const m = d?.postingModel
            const rows = m ? Array.from({ length: m.count }, (_, i) => m.get(i).name + ":" + Math.round((m.get(i).expires - Date.now()) / 60000)) : []
            const strip = devFind(conversationView, "adsstrip")
            const buttons = devAll(strip, "", []).filter(i => i.clicked !== undefined).length
            console.log("DEVADS open", !!d?.visible, "rows", rows.join(","), "boxes", d ? devAll(d, "channelbox", []).map(b => b.text).join(",") : "", "stripbuttons", buttons)
        }
    }
    function devDialog(name) {
        const plain = { settings: settingsDialog, eicons: eiconPicker, browser: browser, status: statusDialog, recent: recentDialog, search: searchDialog, ads: adLibrary, postads: postAds }
        console.log("DEVDIALOG", name, Date.now())
        if (name === "close") for (const d of Object.values(plain).concat([profileScreen, conversationSettings, adLog, reportDialog])) d.close()
        else if (name === "profile") openProfile("Bestie")
        else if (name === "logs") logsRequested(client.conversationInfo(client.selected).logKey)
        else if (name === "convsettings") conversationSettings.openFor(client.selected, client.selected)
        else if (name === "adlog") adLog.openFor("Bestie")
        else if (name === "report") reportDialog.openFor(client.selected, "Bestie")
        else if (name === "reportnone") { reportDialog.openFor("", ""); console.log("DEVREPORT none", reportDialog.get().notice.html.includes("500 lines")) }
        else if (name === "reportchannel") {
            client.send(client.selected, "/clear", false)
            devFind(conversationView, "reportChannel").clicked()
            const d = reportDialog.get()
            console.log("DEVREPORT", d.opened || d.visible, d.title, "|", devFind(d.contentItem, "reporting").text)
            devFind(d.contentItem, "reportText").text = "test"
            d.accept()
        }
        else if (name === "message") { messagePrompt.open(); console.log("DEVMESSAGEOK", messagePrompt.get().standardButton(Dialog.Ok).enabled) }
        else plain[name]?.open()
    }
    function devStillHover(url) {
        const nothing = () => {}
        devAnimSteps.steps = [
            () => preview.pointerMoved(preview.pointer.x >= 0 ? preview.pointer : Qt.point(200, 200)), nothing, () => linkHover(url), nothing, nothing, nothing,
            () => console.log("DEVSTILL before", preview.shown), () => preview.pointerMoved(Qt.point(preview.pointer.x + 1, preview.pointer.y)),
            nothing, nothing, nothing, () => console.log("DEVSTILL after", preview.shown),
        ]
        devAnimSteps.start()
    }
    function devMenuPin(url) {
        devMenuPinSteps.steps = [
            () => linkHover(url), () => {}, () => {}, () => linkHover(""),
            () => linkMenuFor(url), () => { linkMenuItem?.close(); linkPin(url); preview.pointerMoved(Qt.point(300, 300)) },
            () => {}, () => console.log("DEVMENUPIN", preview.shown, preview.pinned),
        ]
        devMenuPinSteps.start()
    }
    function devMenuReopen() {
        devMenuPinSteps.steps = [
            () => userMenuFor("Bestie", client.selected), () => {},
            () => { userMenuItem.close(); userMenuFor("Grumpy Cat", client.selected) },
            () => {}, () => {}, () => console.log("DEVMENUREOPEN", userMenuItem.item.opened, userMenuItem.item.info.name),
        ]
        devMenuPinSteps.start()
    }
    Timer {
        id: devMenuPinSteps
        property var steps: []
        interval: 300
        repeat: true
        onTriggered: steps.length ? steps.shift()() : stop()
    }
    Timer { id: devFollowCheck; interval: 10000; onTriggered: cv.devFollow() }
    Timer {
        id: devLook
        property var steps: []
        property string shown: ""
        interval: 1500
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            if (shown) console.log("DEVCOLORS", shown, Colors.positive, Colors.neutral, Colors.negative, Colors.gold)
            if (steps.length === 0) return stop()
            const c = steps.shift()
            client.setSetting("theme", c)
            shown = c
        }
    }
    Timer {
        id: devSwitch
        property int step: 0
        readonly property var steps: [
            () => client.openChannel("frontpage"),
            () => { cv.devType("front draft"); client.select("_") },
            () => { cv.devSwitch(); cv.devType("console draft"); client.openPrivate("Bestie") },
            () => { cv.devSwitch(); cv.devType("pm draft"); client.select("#frontpage") },
            () => { cv.devSwitch(); client.select("_") },
            () => { cv.devSwitch(); client.select("@bestie") },
            () => cv.devSwitch(),
        ]
        interval: 1500
        repeat: true
        onTriggered: { devMain.item.lastStep = Date.now(); step < steps.length ? steps[step++]() : stop() }
    }
}
