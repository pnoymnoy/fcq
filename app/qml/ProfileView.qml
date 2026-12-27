import QtQuick
import QtQuick.Controls
import fcq
import QtQuick.Layouts

Item {
    id: pv
    required property var client
    property var host: null
    signal closeRequested()
    signal messageRequested(string name)
    focus: true
    Keys.onEscapePressed: closeRequested()
    Keys.onPressed: (event) => {
        if (event.modifiers !== Qt.NoModifier || !info) return
        const f = shownPage(), line = Colors.basePt * 4
        const y = { [Qt.Key_Home]: -Infinity, [Qt.Key_End]: Infinity, [Qt.Key_PageUp]: f.contentY - 0.9 * f.height, [Qt.Key_PageDown]: f.contentY + 0.9 * f.height,
                    [Qt.Key_Up]: f.contentY - line, [Qt.Key_Down]: f.contentY + line }[event.key]
        if (y === undefined) return
        Colors.scrollTo(f, y)
        event.accepted = true
    }

    property var history: []
    property var places: []
    property var returning: null
    property int index: -1
    readonly property string name: index >= 0 ? history[index] : ""
    property var info: null
    property var blocks: []
    property string error: ""
    property bool loading: false
    property bool reloading: false
    property string compare: ""
    /// Kept apart from `info` so changing the comparison only recolors the kinks (nothing reloads
    /// or collapses).
    property var compares: ({})
    property var matches: ({})
    property bool fancy: false
    property var expanded: []
    property bool showInlines: false
    property bool expandCustoms: false
    property int highlightGroup: -1
    property int avatarRevision: 0
    ListModel { id: guestbookModel }
    property int guestbookPage: 0
    property bool guestbookMore: false
    property var friends: null
    property bool bookmarked: false
    property string memo: ""
    readonly property var noCompare: (key, v) => key === "compare" ? undefined : v

    function open(n) {
        if (n === name) return
        leave()
        history = history.slice(0, index + 1).concat([n]).slice(-30)
        places = places.slice(0, index + 1).concat([{ tab: 0, y: 0 }]).slice(-30)
        index = history.length - 1
        load(false)
    }
    function go(delta) {
        leave()
        index = Math.max(0, Math.min(history.length - 1, index + delta))
        load(false)
    }
    function leave() {
        if (index < 0 || !info) return
        const p = places.slice()
        p[index] = { tab: tabs.currentIndex, y: shownPage().contentY }
        places = p
    }
    function shownPage() { return pages.children[tabs.currentIndex].contentItem }
    function load(refresh) {
        host?.previewOff(pv)
        loading = true
        reloading = refresh
        error = ""
        guestbookModel.clear()
        guestbookPage = 0
        guestbookRequest++
        guestbookBusy = false
        friends = null
        if (refresh) loadTab()
        else {
            expanded = []
            showInlines = false
            highlightGroup = -1
            info = null
            blocks = []
            returning = places[index] ?? { tab: 0, y: 0 }
            tabs.currentIndex = 0
            for (const p of [...pages.children, side]) p.contentItem.contentY = p.contentItem.originY - p.contentItem.topMargin
        }
        compare = name.toLowerCase() === client.character.toLowerCase() ? "" : client.character
        expandCustoms = client.settings.auto_expand_custom_kinks === true
        if (refresh) avatarRevision++
        else update()
        client.openProfile(name, refresh)
    }
    function loadTab() {
        if (tabs.currentIndex === 3 && guestbookModel.count === 0) loadGuestbook(0)
        if (tabs.currentIndex === 4 && friends === null) client.profilePart(name, "friends", 0, 0)
    }
    function update() {
        const j = client.profileView(name, compare)
        const v = j ? JSON.parse(j) : null
        if (v) { bookmarked = v.bookmarked === true; memo = v.memo ?? ""; delete v.bookmarked; delete v.memo }
        const mt = v?.match ?? {}
        if (v) delete v.match
        if (JSON.stringify(mt) !== JSON.stringify(matches)) matches = mt
        if (!info || !v) info = v
        else {
            // Fields that didn't change keep their objects, so what shows them (kinks, images)
            // stays as it is.
            const m = {}
            let changed = Object.keys(info).some(k => !(k in v))
            for (const k in v) {
                const same = JSON.stringify(info[k], noCompare) === JSON.stringify(v[k], noCompare)
                m[k] = same ? info[k] : v[k]
                if (!same) changed = true
            }
            if (changed) info = m
        }
        const c = compareMap(v)
        if (JSON.stringify(c) !== JSON.stringify(compares)) compares = c
        fancy = client.settings.standardize_fancy_profiles === true
        renderDescription()
        if (info && returning) {
            tabs.currentIndex = returning.tab
            restoreTimer.restart()
        }
    }
    function updateCompare() {
        const j = client.profileView(name, compare)
        if (!j || !info) return
        const v = JSON.parse(j)
        compares = compareMap(v)
        matches = v.match ?? {}
    }
    function reasonText(r) {
        const what = ({
            "males": qsTr("males"), "females": qsTr("females"), "herms": qsTr("herms"), "male-herms": qsTr("male-herms"),
            "cuntboys": qsTr("cuntboys"), "shemales": qsTr("shemales"), "trans people": qsTr("trans people"),
            "non-binary genders": qsTr("non-binary genders"), "same sex partners": qsTr("same sex partners"),
            "opposite sex partners": qsTr("opposite sex partners"), "female partners": qsTr("female partners"),
            "male partners": qsTr("male partners"), "dominants": qsTr("dominants"), "submissives": qsTr("submissives"),
            "switches (role)": qsTr("switches (role)"), "role reversal": qsTr("role reversal"), "tops": qsTr("tops"),
            "bottoms": qsTr("bottoms"), "switches (position)": qsTr("switches (position)")
        })[r.what]
        if (r.side === "both") return ({ "similar post lengths": qsTr("Similar post lengths"),
            "different post lengths": qsTr("Different post lengths"), "very different post lengths": qsTr("Very different post lengths") })[r.what]
        const phrase = ({ loves: qsTr("loves %1"), likes: qsTr("likes %1"), hesitant: qsTr("hesitant about %1"), no: qsTr("no %1") })[r.verb].arg(what)
        return (r.side === "you" ? qsTr("You: %1") : qsTr("They: %1")).arg(phrase)
    }
    function compareMap(v) {
        const m = {}
        for (const col of Object.values(v?.kinks ?? {}))
            for (const k of col)
                for (const x of [k, ...k.subkinks]) if (x.compare) m[x.id] = x.compare
        return m
    }
    // Scrolls back once the content is that tall (it grows as the description renders), for up to
    // two seconds.
    Timer {
        id: restoreTimer
        interval: 100
        repeat: true
        property int tries: 0
        onRunningChanged: if (running) tries = 0
        onTriggered: {
            const f = pv.shownPage()
            f.contentY = Math.min(pv.returning.y, Math.max(0, f.contentHeight - f.height))
            if (f.contentY >= pv.returning.y - 1 || ++tries >= 20) {
                pv.returning = null
                stop()
            }
        }
    }
    function renderDescription() {
        blocks = info ? JSON.parse(client.profileDescription(name) || "[]") : []
    }
    function toggleCollapse(n) { expanded = Colors.toggle(expanded, n) }
    function linkClicked(link) {
        if (link.startsWith("user:")) open(Colors.userOf(link))
        else if (/^https?:\/\//i.test(link)) Qt.openUrlExternally(link)
    }
    function linkHover(link, scenePos, from) {
        hoveredLink = link
        client.hoverName(link.startsWith("user:") ? Colors.userOf(link) : "")
        host?.previewHover(link, from, false)
    }
    function linkPin(link, from) { host?.linkPin(link, from) }
    function linkMenuFor(link, from) { host?.linkMenuFor(link, from) }
    function userMenuFor(name, key, from) { host?.userMenuFor(name, "", from) }
    property string hoveredLink: ""
    property int guestbookRequest: 0
    property int guestbookWant: 0
    property bool guestbookBusy: false
    function loadGuestbook(page) {
        if (guestbookBusy) return
        guestbookBusy = true
        guestbookWant = page
        client.profilePart(name, "guestbook", page, ++guestbookRequest)
    }

    Connections {
        target: pv.client
        function onColorsRevisionChanged() { pv.renderDescription() }
        function onSettingsChanged() { if (pv.info && pv.fancy !== (pv.client.settings.standardize_fancy_profiles === true)) pv.update() }
        function onBookmarkChanged(n, on) {
            if (n.toLowerCase() === pv.name.toLowerCase()) pv.bookmarked = on
        }
        function onMemoSaved(n, memo) {
            if (n.toLowerCase() === pv.name.toLowerCase()) pv.memo = memo
        }
        function onProfileLoaded(n, err) {
            if (n.toLowerCase() === pv.name.toLowerCase()) { pv.loading = false; pv.error = err; pv.update() }
            else if (n.toLowerCase() === pv.compare.toLowerCase()) pv.updateCompare()
        }
        function onProfilePartLoaded(n, part, json) {
            if (n.toLowerCase() !== pv.name.toLowerCase()) return
            const v = JSON.parse(json)
            if (part === "guestbook" && v.id !== pv.guestbookRequest) return
            if (part === "guestbook") pv.guestbookBusy = false
            if (v.error) { pv.error = v.error; return }
            if (part === "guestbook") {
                pv.guestbookPage = pv.guestbookWant
                for (const p of v.posts) guestbookModel.append({ name: p.name ?? "", isPrivate: !!p.private, time: p.time ?? 0, message: p.message ?? "", reply: p.reply ?? "" })
                pv.guestbookMore = v.next
            }
            else if (part === "friends") pv.friends = v.friends ?? []
        }
    }

    Loader { active: Desktop.dev && Qt.application.arguments.includes("--dev-profile"); source: "DevProfile.qml" }

    readonly property var choiceTitles: ({ fave: qsTr("Favorites"), yes: qsTr("Yes"), maybe: qsTr("Maybe"), no: qsTr("No") })
    function compareColor(c) {
        return ({ fave: Qt.alpha(Colors.positive, 0.45), yes: Qt.alpha(Colors.positive, 0.25),
                  maybe: Qt.alpha(Colors.neutral, 0.3), no: Qt.alpha(Colors.negative, 0.35) })[c] ?? "transparent"
    }

    Rectangle { anchors.fill: parent; color: palette.window }

    Layout.minimumWidth: page.Layout.minimumWidth + 12
    Layout.minimumHeight: page.Layout.minimumHeight + 12
    ColumnLayout {
        id: page
        anchors.fill: parent
        anchors.margins: 6
        spacing: 4

        RowLayout {
            IconButton { icon.name: "go-previous"; text: qsTr("Back"); enabled: pv.index > 0; onClicked: pv.go(-1) }
            IconButton { icon.name: "go-next"; text: qsTr("Forward"); enabled: pv.index < pv.history.length - 1; onClicked: pv.go(1) }
            Label { textFormat: Text.PlainText; text: pv.name; font.bold: true; font.pointSize: Colors.basePt * 1.4; elide: Text.ElideRight; Layout.fillWidth: true }
            Label { visible: pv.reloading && pv.loading; text: qsTr("Loading…"); opacity: 0.7 }
            Label { visible: !pv.loading && !!pv.info && !!pv.info.fetched; text: qsTr("Fetched %1").arg(Colors.time(pv.info?.fetched ?? 0, true)); opacity: 0.6; font.pointSize: Colors.basePt * 0.8 }
            IconButton { icon.name: "view-refresh"; text: qsTr("Reload"); ToolTip.text: text + " (" + reloadKey.nativeText + ")"; onClicked: pv.load(true) }
            Shortcut { id: reloadKey; sequences: [StandardKey.Refresh]; enabled: pv.visible; onActivated: pv.load(true) }
            IconButton { icon.name: "globe"; text: qsTr("Open in browser"); onClicked: Qt.openUrlExternally(pv.client.profileUrl(pv.name)) }
            IconButton { icon.name: "edit-copy"; text: qsTr("Copy link"); onClicked: Clipboard.setText(pv.client.profileUrl(pv.name)) }
        }
        Label { visible: pv.error !== ""; text: pv.error; textFormat: Text.PlainText; color: Colors.negative; wrapMode: Text.Wrap; Layout.fillWidth: true }

        RowLayout {
            visible: !!pv.info
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8

            ScrollArea {
                id: side
                Layout.preferredWidth: 230
                Layout.fillHeight: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: parent.width
                    spacing: 4
                    Image {
                        Layout.preferredWidth: 200
                        Layout.preferredHeight: 200
                        Layout.alignment: Qt.AlignHCenter
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        source: pv.name ? "https://static.f-list.net/images/avatar/" + encodeURIComponent(pv.name.toLowerCase()) + ".png"
                                          + (pv.avatarRevision ? "?fcq-refresh=" + pv.avatarRevision : "") : ""
                    }
                    SelText { visible: text !== ""; text: pv.info?.title ?? ""; font.italic: true; Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: 2
                        columnSpacing: 4
                        rowSpacing: 4
                        PushButton { Layout.fillWidth: true; text: qsTr("Message"); icon.source: Desktop.ownIcon("comment", String(palette.buttonText)); visible: !(pv.info?.self); onClicked: pv.messageRequested(pv.name) }
                        PushButton { Layout.fillWidth: true; text: qsTr("Memo…"); icon.source: Desktop.ownIcon("note-sticky", String(palette.buttonText)); visible: !(pv.info?.self); onClicked: memoDialog.openFor(pv.name, pv.memo) }
                        PushButton {
                            Layout.fillWidth: true
                            Layout.columnSpan: 2
                            visible: !(pv.info?.self) && !(pv.info?.preventBookmarks && !pv.bookmarked)
                            text: pv.bookmarked ? qsTr("Unbookmark") : qsTr("Bookmark")
                            icon.name: pv.bookmarked ? "bookmark-remove" : "bookmark-new"
                            onClicked: pv.client.setBookmark(pv.name, !pv.bookmarked)
                        }
                    }
                    Repeater {
                        model: pv.info?.badges ?? []
                        Label { required property string modelData; text: "◆ " + modelData; color: Colors.gold }
                    }
                    Facts { facts: pv.info?.quick ?? []; matches: pv.matches }
                    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: palette.mid; visible: (pv.info?.quickRp ?? []).length > 0 }
                    Facts { facts: pv.info?.quickRp ?? []; matches: pv.matches }
                    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: palette.mid }
                    Facts { facts: pv.info?.stats ?? [] }
                    Label { visible: (pv.info?.characters ?? []).length > 0; text: qsTr("Other characters"); font.bold: true; Layout.topMargin: 6 }
                    Repeater {
                        model: pv.info?.characters ?? []
                        ItemDelegate {
                            required property string modelData
                            Layout.fillWidth: true
                            onClicked: pv.open(modelData)
                            onHoveredChanged: pv.client.hoverName(hovered ? modelData : "")
                            contentItem: RowLayout {
                                Avatar { name: modelData; size: 24 }
                                Label { textFormat: Text.PlainText; text: modelData; Layout.fillWidth: true; elide: Text.ElideRight }
                            }
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Label {
                    visible: pv.memo !== ""
                    text: qsTr("Memo: %1").arg(pv.memo)
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    padding: 6
                    background: Rectangle { color: Qt.alpha(palette.highlight, 0.15); radius: 3 }
                }
                RowLayout {
                    Layout.fillWidth: true
                    TabBar {
                        id: tabs
                        Layout.fillWidth: true
                        AppTabButton { text: qsTr("Overview"); width: implicitWidth }
                        AppTabButton { text: qsTr("Info"); width: implicitWidth }
                        AppTabButton { text: qsTr("Images (%1)").arg(pv.info?.images?.length ?? 0); width: implicitWidth }
                        AppTabButton { text: qsTr("Guestbook"); width: visible ? implicitWidth : 0; visible: pv.info?.guestbook === true }
                        AppTabButton { text: qsTr("Friends"); width: visible ? implicitWidth : 0; visible: pv.info?.showFriends === true }
                        onCurrentIndexChanged: pv.loadTab()
                    }
                    PushButton { Layout.alignment: Qt.AlignBottom; text: qsTr("Friend…"); icon.name: "list-add-user"; visible: !(pv.info?.self); onClicked: friendDialog.openFor(pv.name) }
                }
                StackLayout {
                    id: pages
                    currentIndex: tabs.currentIndex
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    ScrollArea {
                        id: overview
                        // The scroll bar's room is kept even while hidden: inline images scale to
                        // the width, so making room only when it shows can shrink the content until
                        // it isn't needed, then grow it back, several times a second.
                        rightPadding: ScrollBar.vertical && ScrollBar.vertical.interactive ? ScrollBar.vertical.implicitWidth : 0
                        contentWidth: Math.max(availableWidth, 4 * 150 + 18)
                        ColumnLayout {
                            id: overviewColumn
                            width: overview.contentWidth
                            spacing: 8
                            ProfileBlocks {
                                Layout.fillWidth: true
                                Layout.maximumWidth: overview.availableWidth
                                // Room for what Qt draws above the first line (tops of large or
                                // accented letters), which the page's edge would cut off.
                                Layout.topMargin: 4
                                model: pv.blocks
                                view: pv
                            }
                            Rectangle { Layout.fillWidth: true; Layout.maximumWidth: overview.availableWidth; implicitHeight: 1; color: palette.mid }
                            Flow {
                                Layout.fillWidth: true
                                Layout.maximumWidth: overview.availableWidth
                                spacing: 6
                                PushButton { text: pv.expandCustoms ? qsTr("Collapse Custom Kinks") : qsTr("Expand Custom Kinks"); icon.name: pv.expandCustoms ? "go-up" : "go-down"; onClicked: pv.expandCustoms = !pv.expandCustoms }
                                Label { text: qsTr("Compare with"); height: 32; verticalAlignment: Text.AlignVCenter }
                                KeyComboBox {
                                    readonly property var options: [""].concat(Array.from(pv.client.characters))
                                    model: options.map(o => o || qsTr("Nobody"))
                                    currentIndex: Math.max(0, options.findIndex(o => o.toLowerCase() === pv.compare.toLowerCase()))
                                    onActivated: (i) => { pv.compare = options[i]; pv.updateCompare() }
                                }
                                Label { text: qsTr("Highlight"); height: 32; verticalAlignment: Text.AlignVCenter }
                                KeyComboBox {
                                    readonly property var groups: [{ id: -1, name: qsTr("Nothing") }].concat(pv.info?.groups ?? [])
                                    model: groups.map(g => g.name)
                                    onActivated: (i) => pv.highlightGroup = groups[i].id
                                }
                            }
                            Row {
                                spacing: 6
                                Repeater {
                                    model: ["fave", "yes", "maybe", "no"]
                                    ColumnLayout {
                                        id: column
                                        required property string modelData
                                        width: (overviewColumn.width - 18) / 4
                                        spacing: 1
                                        Label { text: pv.choiceTitles[column.modelData]; font.bold: true; font.pointSize: Colors.basePt * 1.1 }
                                        Repeater {
                                            model: pv.info?.kinks?.[column.modelData] ?? []
                                            KinkItem { required property var modelData; kink: modelData; Layout.fillWidth: true }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    ScrollArea {
                        id: infoTab
                        contentWidth: availableWidth
                        GridLayout {
                            width: infoTab.availableWidth
                            columns: Math.max(1, Math.min(pv.info?.info?.length ?? 1, Math.floor(infoTab.availableWidth / 280)))
                            uniformCellWidths: true
                            columnSpacing: 16
                            Repeater {
                                model: pv.info?.info ?? []
                                ColumnLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Layout.alignment: Qt.AlignTop
                                    Label { text: modelData.group; font.bold: true; font.pointSize: Colors.basePt * 1.1; Layout.topMargin: 6 }
                                    Facts { facts: modelData.items; matches: pv.matches }
                                }
                            }
                        }
                    }

                    ScrollArea {
                        GridView {
                            clip: true
                            cellWidth: 170
                            cellHeight: 170
                            model: pv.info?.images ?? []
                            delegate: ItemDelegate {
                                id: thumb
                                required property var modelData
                                width: 166
                                height: 166
                                onClicked: { viewer.source = modelData.full; viewer.open() }
                                contentItem: Image { source: thumb.modelData.thumb; fillMode: Image.PreserveAspectFit; asynchronous: true }
                                IconButton {
                                    z: 1    // over the picture
                                    visible: thumb.hovered || hovered
                                    anchors { top: parent.top; right: parent.right; margins: 4 }
                                    icon.name: "globe"
                                    flat: false
                                    text: qsTr("Open in browser")
                                    onClicked: Qt.openUrlExternally(thumb.modelData.full)
                                }
                                PlainToolTip {
                                    visible: thumb.hovered && thumb.modelData.description !== ""
                                    plainText: thumb.modelData.description
                                }
                            }
                        }
                    }

                    ScrollArea {
                        ListView {
                            id: guestbookList
                            clip: true
                            spacing: 8
                            model: guestbookModel
                            delegate: ColumnLayout {
                                id: post
                                required property int index
                                required property string name
                                required property bool isPrivate
                                required property var time
                                required property string message
                                required property string reply
                                width: ListView.view.width - 16
                                RowLayout {
                                    Avatar { name: post.name; size: 32 }
                                    Label {
                                        textFormat: Text.PlainText
                                        text: post.isPrivate ? qsTr("%1 (private)").arg(post.name) : post.name
                                        font.bold: true
                                        TapHandler { onTapped: pv.open(post.name) }
                                        HoverHandler { cursorShape: Qt.PointingHandCursor; onHoveredChanged: pv.client.hoverName(hovered ? post.name : "") }
                                    }
                                    Label { text: post.time ? Colors.time(post.time, true) : ""; opacity: 0.6 }
                                }
                                ProfileBlocks {
                                    Layout.fillWidth: true
                                    model: pv.client.colorsRevision >= 0 ? JSON.parse(pv.client.guestbookBbcode(post.message) || "[]") : []
                                    view: pv
                                    prefix: "m" + post.index + ":"
                                }
                                ProfileBlocks {
                                    visible: post.reply !== ""
                                    Layout.fillWidth: true
                                    Layout.leftMargin: 24
                                    model: pv.client.colorsRevision >= 0 && post.reply ? JSON.parse(pv.client.guestbookBbcode("[i]" + qsTr("Reply:") + "[/i] " + post.reply) || "[]") : []
                                    view: pv
                                    prefix: "r" + post.index + ":"
                                }
                            }
                            footer: PushButton {
                                visible: pv.guestbookMore
                                text: qsTr("Older posts"); icon.name: "go-down"
                                onClicked: pv.loadGuestbook(pv.guestbookPage + 1)
                            }
                        }
                    }

                    ScrollArea {
                        id: friendsTab
                        contentWidth: availableWidth
                        Flow {
                            width: friendsTab.availableWidth
                            spacing: 6
                            Label { visible: pv.friends === null; text: qsTr("Loading…") }
                            Repeater {
                                model: pv.friends ?? []
                                ItemDelegate {
                                    required property var modelData
                                    onClicked: pv.open(modelData.name)
                                    onHoveredChanged: pv.client.hoverName(hovered ? modelData.name : "")
                                    contentItem: RowLayout {
                                        Avatar { name: modelData.name; size: 32 }
                                        Label { textFormat: Text.PlainText; text: modelData.name }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Item {
            visible: !pv.info
            Layout.fillHeight: true
            Layout.fillWidth: true
            ColumnLayout {
                anchors.centerIn: parent
                visible: pv.loading
                BusyIndicator { Layout.alignment: Qt.AlignHCenter; running: parent.visible }
                Label { text: qsTr("Loading…"); opacity: 0.7; Layout.alignment: Qt.AlignHCenter }
            }
        }
    }

    component SelText: TextEdit {
        id: sel
        readOnly: true
        selectByMouse: true
        textFormat: TextEdit.PlainText
        property bool created: false
        Component.onCompleted: created = true
        wrapMode: created ? TextEdit.Wrap : TextEdit.NoWrap
        color: palette.text
        selectionColor: palette.highlight
        selectedTextColor: palette.highlightedText
        font: Qt.application.font
        TapHandler { acceptedButtons: Qt.RightButton; onTapped: { fieldMenu.field = sel; fieldMenu.openAtPointer() } }
    }
    AppMenu {
        id: fieldMenu
        property var field: null
        AppMenuItem { text: qsTr("Copy"); icon.name: "edit-copy"; enabled: (fieldMenu.field?.selectedText ?? "") !== ""; onTriggered: fieldMenu.field.copy() }
    }

    component Facts: GridLayout {
        id: factGrid
        property var facts: []
        property var matches: ({})
        columns: 2
        columnSpacing: 8
        Layout.fillWidth: true
        Repeater {
            id: factCells
            model: parent.facts.length * 2
            SelText {
                required property int index
                readonly property var fact: parent.facts[Math.floor(index / 2)]
                readonly property bool link: index % 2 === 1 && !!fact.link
                readonly property var match: fact.id ? parent.matches[fact.id] : undefined
                property Item value: null
                Component.onCompleted: if (index % 2 === 1) factCells.itemAt(index - 1).value = this
                text: index % 2 === 0 ? fact.label : fact.date ? Colors.date(fact.date) : fact.value
                font.bold: index % 2 === 0
                font.underline: link
                color: link ? palette.link : palette.text
                Layout.fillWidth: index % 2 === 1
                Layout.preferredWidth: index % 2 === 0 ? Math.min(implicitWidth, 100) : -1
                Layout.maximumWidth: index % 2 === 0 ? 100 : -1
                TapHandler { enabled: parent.link; onTapped: Qt.openUrlExternally(parent.fact.link) }
                HoverHandler { enabled: parent.link; cursorShape: Qt.PointingHandCursor }
                Layout.alignment: Qt.AlignTop
                Rectangle {
                    visible: index % 2 === 0 && !!parent.match
                    z: -1
                    x: -2
                    y: -2
                    width: factGrid.width + 4
                    height: Math.max(parent.height, parent.value?.height ?? 0) + 4
                    radius: 2
                    color: pv.compareColor(parent.match?.level ?? "")
                }
                HoverHandler { id: matchHover }
                PlainToolTip {
                    visible: matchHover.hovered && !!parent.match
                    plainText: (parent.match?.reasons ?? []).map(pv.reasonText).join("\n")
                }
            }
        }
    }

    // One tooltip for all kinks (a profile can list hundreds, and a tooltip each is a popup each).
    PlainToolTip {
        id: kinkTip
        property Item owner: null
        parent: owner
        visible: owner !== null
        plainText: owner?.kink.description ?? ""
    }

    component KinkLabel: Label {
        id: kl
        property var kink
        property bool open: false
        signal toggled()
        Layout.fillWidth: true
        textFormat: Text.PlainText
        text: (kink.custom ? (kink.subkinks.length ? (open ? "▾ " : "▸ ") : "✎ ") : "") + kink.name
        wrapMode: Text.Wrap
        font.bold: kink.custom
        readonly property bool highlighted: kink.group >= 0 && kink.group === pv.highlightGroup
        font.underline: highlighted
        padding: 2
        background: Rectangle {
            color: kl.highlighted ? Qt.alpha(palette.highlight, 0.3) : pv.compareColor(pv.compares[kl.kink.id] ?? "")
            radius: 2
        }
        readonly property bool tipWanted: hover.hovered && kink.description !== "" && !(kink.custom && open)
        onTipWantedChanged: if (tipWanted) kinkTip.owner = kl; else if (kinkTip.owner === kl) kinkTip.owner = null
        HoverHandler { id: hover; cursorShape: kl.kink.custom ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { enabled: kl.kink.custom; onTapped: kl.toggled() }
    }

    component KinkItem: ColumnLayout {
        id: k
        property var kink
        property bool open: pv.expandCustoms
        Connections { target: pv; function onExpandCustomsChanged() { k.open = pv.expandCustoms } }
        spacing: 0
        KinkLabel { kink: k.kink; open: k.open; onToggled: k.open = !k.open }
        Label {
            visible: k.kink.custom && k.open && k.kink.description !== ""
            text: k.kink.description
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            opacity: 0.75
            Layout.fillWidth: true
            Layout.leftMargin: 12
        }
        Repeater {
            model: k.kink.custom && k.open ? k.kink.subkinks : []
            KinkLabel { required property var modelData; kink: modelData; Layout.leftMargin: 12 }
        }
    }

    Popup {
        id: viewer
        palette: ApplicationWindow.window?.palette ?? undefined
        property alias source: full.source
        z: 400    // over the profile dialog (a popup in the same overlay)
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: parent ? parent.width * 0.9 : 400
        height: parent ? parent.height * 0.9 : 400
        modal: true
        focus: true
        onClosed: { full.source = ""; pv.forceActiveFocus() }
        contentItem: Item {
            // GIFs loop as in link previews. `playing` has to be set again for every source of this
            // AnimatedImage (see LinkPreview).
            AnimatedImage {
                id: full
                anchors.fill: parent
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                cache: false
                onStatusChanged: if (status === Image.Ready) playing = true
                TapHandler { onTapped: viewer.close() }
            }
            Label {
                anchors.centerIn: parent
                visible: full.implicitWidth <= 0
                text: full.status === Image.Loading ? qsTr("Loading…") : qsTr("This image can't be shown.")
            }
            IconButton {
                z: 1
                anchors { top: parent.top; right: parent.right; margins: 4 }
                icon.name: "globe"
                flat: false
                text: qsTr("Open in browser")
                onClicked: Qt.openUrlExternally(full.source)
            }
        }
    }

    Dialog {
        id: memoDialog
        palette: ApplicationWindow.window?.palette ?? undefined
        property string target: ""
        function openFor(name, memo) { target = name; memoText.text = memo; open() }
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(420, parent.width - 20)
        modal: true
        focus: true
        onClosed: pv.forceActiveFocus()
        title: qsTr("Memo for %1").arg(target)
        standardButtons: Dialog.Save | Dialog.Cancel
        Component.onCompleted: standardButton(Dialog.Save).enabled = Qt.binding(() => memoText.length <= 1000)
        ColumnLayout {
            width: parent.width
            TextArea {
                id: memoText
                Layout.fillWidth: true
                implicitHeight: 160
                wrapMode: TextEdit.Wrap
                placeholderText: qsTr("Only you can see this.")
            }
            Label {
                Layout.alignment: Qt.AlignRight
                text: memoText.length + " / 1000"
                color: memoText.length > 1000 ? Colors.negative : palette.text
                opacity: 0.6
                font.pointSize: Colors.basePt * 0.8
            }
        }
        onAccepted: pv.client.saveMemo(target, memoText.text)
    }

    FriendDialog { id: friendDialog; client: pv.client; onClosed: pv.forceActiveFocus() }
    LinkStatus { link: pv.hoveredLink }
}
