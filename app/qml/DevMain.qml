import QtQuick
import QtQuick.Controls
import fcq

Item {
    id: dev
    readonly property var args: Qt.application.arguments
    property int stepsLeft: [["--dev-open", "|"], ["--dev-mouse", ";"], ["--dev-profile", ";"]].reduce((n, [option, separator]) => n + (args.includes(option) ? args[args.indexOf(option) + 1].split(separator).length : 0), 0)
    property double lastStep: 0
    function stepDone() { stepsLeft--; lastStep = Date.now() }
    Timer {
        readonly property int at: args.indexOf("--dev-tabs")
        running: at > 0
        interval: 1
        onTriggered: { for (let i = 1; i < Number(args[at + 1]); ++i) win.newTab(); bar.currentIndex = 0 }
    }
    Timer {
        readonly property int at: args.indexOf("--select")
        running: at > 0
        interval: 3000
        onTriggered: tabs.itemAt(0).client.select(args[at + 1])
    }
    Timer {
        running: args.includes("--dev-lookups")
        interval: 3000
        onTriggered: {
            for (let i = 0; i < tabs.count; ++i) {
                tabs.itemAt(i).client.previewResolved.connect(() => console.log("DEVLOOKUP tab", i))
                tabs.itemAt(i).client.previewResolve("http://127.0.0.1:8722/media/wide.png", true, 0)
            }
        }
    }
    Timer {
        readonly property int at: args.indexOf("--grab")
        readonly property int settle: 2000
        running: at > 0
        interval: Number(args[at + 2] || 1500)
        onTriggered: {
            // A slow machine's steps come late.
            const wait = dev.stepsLeft > 0 ? settle : dev.lastStep + settle - Date.now()
            if (wait > 0) { interval = wait; return restart() }
            tabs.itemAt(0).client.devGrab(args[at + 1])
            console.log("DEVGRAB done")
            win.quit()
        }
    }
    Timer {
        running: args.includes("--dev-idle")
        interval: 1
        onTriggered: { idleStatus.target = tabs.itemAt(0).client; console.log("DEVIDLE supported", Desktop.idleSupported()) }
    }
    Connections {
        id: idleStatus
        target: null
        function onOwnStatusChanged() { console.log("DEVIDLE status", target.ownStatus, JSON.stringify(target.ownStatusMessage)) }
    }
    function visibleNames(item, out) {
        for (const c of item.children) {
            if (c.objectName && c.visible) out.push(c.objectName)
            visibleNames(c, out)
        }
        return out
    }
    function findNamed(item, name) {
        for (const c of item.children) {
            if (c.objectName === name) return c
            const f = findNamed(c, name)
            if (f) return f
        }
        return null
    }
    Timer {
        readonly property int at: args.indexOf("--dev-bring")
        running: at > 0
        interval: 1500
        onTriggered: {
            const d = bring.item
            console.log("DEVBRING dialog", d?.visible ?? false, "waiting", win.bringing, "folders", d?.folders.filter(f => f.found).map(f => f.path.split(/[\\/]/).slice(-3).join("/")).join(","),
                        "boxes", d ? visibleNames(d.contentItem, []).join(",") : "")
            if (args[at + 1] === "watch" || (args[at + 1] === "cancel" && !d)) {
                if (args[at + 1] === "cancel") cancelSoon.start()
                return watch.start()
            }
            if (!d) return
            if (args[at + 1] === "later") { d.reject(); console.log("DEVBRING after Not now, waiting", win.bringing) }
            else if (args[at + 1] === "go" || args[at + 1] === "copy" || args[at + 1] === "cancel") {
                if (args[at + 1] !== "go") findNamed(d.contentItem, "copyLogs").checked = true
                console.log("DEVBRING backup box", findNamed(d.contentItem, "importBackup").visible)
                d.accept()
                if (args[at + 1] === "cancel") cancelSoon.start()
                watch.start()
            }
        }
    }
    Timer {
        id: watch
        interval: 200
        repeat: true
        onTriggered: {
            if (!transfer.item?.done) return
            stop()
            console.log("DEVBRING notice", transfer.item.status.text.replace(/\n+/g, " | "))
            if (cancelSoon.fired) return okSoon.start()   // once the button is laid out
            transfer.item.accept()
            console.log("DEVBRING done, waiting", win.bringing)
        }
    }
    Timer { id: okSoon; interval: 300; onTriggered: { dev.clickButton(qsTr("OK")); console.log("DEVBRING done, waiting", win.bringing); after.start() } }
    function clickButton(text) {
        const row = transfer.item.footer.contentItem
        const b = Array.from(row.children).find(c => c.text === text && c.visible)
        if (!b) return console.log("DEVBRING no visible button", text)
        const p = b.mapToItem(null, b.width / 2, b.height / 2)
        for (const what of [0, 1, 3]) win.first.devMouse(what, p.x, p.y)
    }
    Timer { id: cancelSoon; property bool fired: false; interval: 1000; onTriggered: { fired = true; console.log("DEVBRING cancel at", transfer.item.status.step); dev.clickButton(qsTr("Cancel")) } }
    Timer { id: after; interval: 1500; onTriggered: console.log("DEVBRING after Ok, shown", transfer.item.visible, "waiting", win.bringing) }
    Connections {
        target: confirm
        enabled: args.some(a => a.split("|").includes("logoutbutton"))
        function onOpened() {
            console.log("DEVLOGOUT asked", question.text)
            confirm.accept()
            console.log("DEVLOGOUT tabs", tabModel.count, "phase", tabs.itemAt(0).client.phase)
        }
    }
    // `--dev-closetab <i>`: shows tab i, closes it (Log Out accepted), then says where focus went.
    Timer {
        readonly property int at: args.indexOf("--dev-closetab")
        running: at > 0
        interval: 5000
        onTriggered: {
            const i = Number(args[at + 1])
            bar.setCurrentIndex(i)
            win.closeTab(i)
            if (confirm.visible) confirm.accept()
            closeTabAfter.start()
        }
    }
    Timer {
        id: closeTabAfter
        interval: 1500
        onTriggered: { const f = win.activeFocusItem; console.log("DEVCLOSETAB current", bar.currentIndex, "phase", tabs.itemAt(bar.currentIndex).client.phase, "focus", String(f).split("_")[0], f?.visible) }
    }
    Timer {
        readonly property int at: args.indexOf("--dev-close")
        running: at > 0
        interval: 4000
        onTriggered: {
            const how = args[at + 1]
            if (how === "tray") { win.hide(); tray.quitRequested() }
            else win.close()
            console.log("DEVCLOSE", how, "asked", confirm.visible, JSON.stringify(confirm.title), "prompt", closePrompt.visible, "visible", win.visible, "tray", tray.available)
            if (how === "pick") { win.closeAs("quit"); console.log("DEVCLOSE picked quit, asked", confirm.visible) }
            else if (confirm.visible) confirm.reject()
        }
    }
    Connections {
        target: restartPrompt
        enabled: args.includes("restart")
        function onOpened() { console.log("DEVRESTART offered", restartPrompt.popupType === Popup.Window ? "window" : "inline"); win.restart() }
    }
}
