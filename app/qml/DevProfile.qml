import QtQuick

Item {
    function devWalk(item, test, out) {
        out = out ?? []
        if (test(item)) out.push(item)
        for (const c of Array.from(item.children ?? [])) devWalk(c, test, out)
        return out
    }
    Timer {
        readonly property int at: Qt.application.arguments.indexOf("--dev-profile")
        property var devPost: null
        property var steps: Qt.application.arguments[at + 1].split(";")
        running: steps.length > 0 && pv.info !== null && !pv.loading
        interval: 400
        repeat: true
        onTriggered: {
            const step = steps[0]
            steps = steps.slice(1)
            devMain.item.stepDone()
            if (step.startsWith("tab:")) tabs.currentIndex = parseInt(step.slice(4))
            else if (step.startsWith("toggle:")) pv.toggleCollapse(step.slice(7))
            else if (step === "image") { viewer.source = pv.info.images[0].full; viewer.open() }
            else if (step === "viewer") console.log("PROFILE viewer", full.status === Image.Ready, full.playing, "frame", full.currentFrame)
            else if (step.startsWith("key:")) pv.client.devKey(parseInt(step.slice(4)), 0)
            else if (step.startsWith("compare:")) { const b = pv.blocks, i = pv.info; pv.compare = step.slice(8); pv.updateCompare(); console.log("PROFILE compared", Object.keys(pv.compares).length, "matched", Object.keys(pv.matches).map(k => k + "=" + pv.matches[k].level).join(","), "in place", pv.blocks === b && pv.info === i) }
            else if (step.startsWith("kinks:")) console.log("PROFILE kinks", step.slice(6), devWalk(pv, i => i.kink?.custom === true && i.open !== undefined && i.toggled === undefined).map(i => i.open).join(","))
            else if (step === "kinktoggle") devWalk(pv, i => i.kink?.custom === true && i.toggled !== undefined)[0].toggled()
            else if (step === "expandall") pv.expandCustoms = !pv.expandCustoms
            else if (step === "headkey") {
                const h = devWalk(pv, i => i.activeFocusOnTab === true && i.Accessible.role === Accessible.Button && i.Accessible.name !== "")[0]
                const before = pv.expanded.length
                h.forceActiveFocus()
                pv.client.devKey(Qt.Key_Return, 0)
                console.log("PROFILE headkey", h.activeFocus, "name", h.Accessible.name, "expanded", before, "->", pv.expanded.length)
            }
            else if (step === "reload") pv.load(true)
            else if (step === "more") { devPost = guestbookList.itemAtIndex(0); pv.loadGuestbook(pv.guestbookPage + 1) }
            else if (step === "images") console.log("PROFILE images", devWalk(pv, i => i.place !== undefined && i.shown !== undefined).map(i => i.shown ? i.children[0].status === Image.Ready : "hidden").join(","))
            else if (step === "reveal") devWalk(pv, i => i.place !== undefined && i.shown === false)[0].children[1].clicked()
            else if (step === "gbox") console.log("PROFILE guestbook", devWalk(guestbookList, i => typeof i.key === "string" && i.open !== undefined).map(i => i.key + "=" + i.open).join(","))
            else if (step === "kept") console.log("PROFILE kept", pv.expanded.length, "posts", guestbookModel.count, "same", guestbookList.itemAtIndex(0) === devPost)
            else if (step === "where") console.log("PROFILE", pv.name, "tab", tabs.currentIndex, "y", Math.round(pv.shownPage().contentY), "x", Math.round(pv.shownPage().contentX), "of", Math.round(pv.shownPage().contentHeight - pv.shownPage().height))
        }
    }
}
