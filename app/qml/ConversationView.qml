import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import fcq

Item {
    id: view
    required property QtObject conversation
    readonly property string key: conversation?.key ?? ""
    readonly property string kind: conversation?.kind ?? ""
    readonly property RowModel messages: conversation?.messages ?? null
    readonly property RowModel members: conversation?.members ?? null
    readonly property TextArea input: editor.input
    readonly property var toolbar: editor.toolbar
    property string lastSent: ""
    property string lastText: ""
    required property var client
    required property var host

    readonly property var info: client.conversationRevision >= 0 ? client.conversationInfo(key) : ({})
    readonly property bool canAd: kind === "channel" && info.serverMode !== "chat"
    readonly property bool adOnly: kind === "channel" && info.serverMode === "ads"
    property bool adToggle: false
    readonly property bool sendingAd: adOnly || (canAd && adToggle)
    readonly property var partner: kind === "private" && client.conversationRevision >= 0 ? client.user(info.name ?? "", key) : ({})
    readonly property double lastRead: info.lastRead ?? -1
    readonly property string partnerName: kind === "private" ? (info.name ?? "") : ""
    property int memoTick: 0
    readonly property string memo: partnerName && memoTick >= 0 ? client.cachedMemo(partnerName) : ""
    property bool byStatus: false
    readonly property bool narrow: width - dock.SplitView.preferredWidth - 5 < 400
    onNarrowChanged: if (!narrow) userDrawer.close()

    function showFilter() {
        filterBar.visible = true
        filterField.forceActiveFocus()
        filterField.selectAll()
    }
    function hideFilter() {
        filterBar.visible = false
        filterField.text = ""
        client.setMessageFilter(key, "")
        input.forceActiveFocus()
    }
    Shortcut { sequences: [StandardKey.Find]; enabled: view.visible; onActivated: view.showFilter() }

    onVisibleChanged: if (visible) input.forceActiveFocus()

    property bool restoring: false
    property string loaded: ""
    property var kept: ({})
    property var expandedAds: []
    function saveDraft() {
        if (draftTimer.running) { draftTimer.stop(); client.setDraft(loaded, input.text) }
    }
    onKeyChanged: switched()
    Component.onCompleted: switched()
    function switched() {
        if (loaded) {
            saveDraft()
            kept[loaded] = { lastSent: lastSent, adToggle: adToggle }
            if (filterBar.visible) {
                filterBar.visible = false
                filterField.text = ""
                filterTimer.stop()
                client.setMessageFilter(loaded, "")
            }
            if (memberFilter.text || byStatus) client.setMemberView(loaded, "", false)
        }
        loaded = key
        lastSent = kept[key]?.lastSent ?? ""
        adToggle = kept[key]?.adToggle ?? false
        about.expanded = false
        messageSelection.clear()
        restoring = true
        input.text = key ? client.draft(key) : ""
        input.cursorPosition = input.text.length
        memberFilter.text = ""
        restoring = false
        if (byStatus && key) client.setMemberView(key, "", true)
        if (visible) input.forceActiveFocus()
    }
    Component.onDestruction: if (client) saveDraft()
    // In case the client goes before the views do on quit.
    Connections {
        target: Qt.application
        function onAboutToQuit() { view.client?.disconnect() }
    }
    Timer { id: draftTimer; interval: 1000; onTriggered: view.client.setDraft(view.loaded, input.text) }

    Connections {
        target: view.client
        function onLoggingOut() {
            view.saveDraft()
            view.kept = {}
        }
        function onProfileLoaded(name) {
            if (name.toLowerCase() === view.partnerName.toLowerCase()) ++view.memoTick
        }
        function onMemoSaved(name) {
            if (name.toLowerCase() === view.partnerName.toLowerCase()) ++view.memoTick
        }
        function onUnsent(key, text, ad) {
            if (key !== view.key) {
                const draft = view.client.draft(key)
                view.client.setDraft(key, draft ? draft + "\n" + text : text)
                if (ad) view.kept[key] = Object.assign(view.kept[key] ?? {}, { adToggle: true })
                return
            }
            input.text = input.text ? input.text + "\n" + text : text
            if (ad) view.adToggle = true
        }
    }

    Loader { id: devLoader; active: Desktop.dev; source: "DevView.qml" }
    property alias dev: devLoader.item

    readonly property var scrollKeys: [Qt.Key_Up, Qt.Key_Down, Qt.Key_PageUp, Qt.Key_PageDown, Qt.Key_Home, Qt.Key_End]
    function scrollMessages(key) {
        const l = messageList
        l.userScrolled = Date.now()
        if (key === Qt.Key_Home) l.positionViewAtBeginning()
        else if (key === Qt.Key_End) l.toNewest()
        else {
            const by = key === Qt.Key_Up ? -3 * host.fontSize : key === Qt.Key_Down ? 3 * host.fontSize
                     : (key === Qt.Key_PageUp ? -0.9 : 0.9) * l.height
            Colors.scrollTo(l, l.contentY + by)
        }
    }

    function scrollList(l, event) {
        if (event.key === Qt.Key_Home) l.positionViewAtBeginning()
        else if (event.key === Qt.Key_End) l.positionViewAtEnd()
        else if (event.key === Qt.Key_PageUp) Colors.scrollTo(l, l.contentY - 0.9 * l.height)
        else if (event.key === Qt.Key_PageDown) Colors.scrollTo(l, l.contentY + 0.9 * l.height)
        else return
        event.accepted = true
    }

    function sendInput() {
        const text = input.text
        if (!text.trim()) return
        const err = client.send(key, text, sendingAd)
        if (err) return host.showError(err)
        lastSent = text
        input.text = ""
    }

    Splitter {
        anchors.fill: parent
        onResizingChanged: if (!resizing && dock.visible) {
            client.setSetting("user_list_width", Math.round(dock.width))
            dock.SplitView.preferredWidth = Qt.binding(() => view.host.userListWidth)
        }

        ColumnLayout {
            SplitView.fillWidth: true
            spacing: 0

            RowLayout {
                Layout.margins: 6
                RowLayout {
                    readonly property bool person: view.kind === "private"
                    Layout.fillWidth: true
                    Layout.maximumWidth: implicitWidth
                    Avatar { visible: parent.person && view.host.showAvatars; name: view.info.name ?? ""; size: 24; status: view.partner.status ?? "" }
                    Label {
                        textFormat: Text.PlainText
                        text: view.info.name ?? ""
                        font.bold: true
                        font.pointSize: Colors.basePt * 1.2
                        font.underline: parent.person && partnerHover.hovered
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                    }
                    HoverHandler {
                        id: partnerHover
                        enabled: parent.person
                        cursorShape: Qt.PointingHandCursor
                        onHoveredChanged: view.client.hoverName(hovered ? (view.info.name ?? "") : "")
                    }
                    TapHandler { enabled: parent.person; onTapped: view.host.openProfile(view.info.name) }
                    TapHandler { enabled: parent.person; acceptedButtons: Qt.RightButton; onTapped: view.host.userMenuFor(view.info.name, view.key) }
                }
                IconButton {
                    visible: about.bbcode !== ""
                    icon.name: about.expanded ? "go-up" : "go-down"
                    text: about.expanded ? view.kind === "private" ? qsTr("Hide status message") : qsTr("Hide description")
                                         : view.kind === "private" ? qsTr("Show status message") : qsTr("Show description")
                    onClicked: about.expanded = !about.expanded
                }
                Item { Layout.fillWidth: true }
                ToolButton { visible: view.kind === "private"; text: qsTr("Ads"); icon.source: Desktop.ownIcon("rectangle-ad", String(palette.buttonText)); onClicked: view.host.showAdLog(view.info.name) }
                ToolButton { visible: view.kind === "private"; text: qsTr("Channels"); icon.source: Desktop.ownIcon("hashtag", String(palette.buttonText)); onClicked: view.host.showSharedChannels(view.info.name) }
                IconButton { display: AbstractButton.TextBesideIcon; visible: view.kind !== "console"; text: qsTr("Settings…"); icon.name: "configure"; onClicked: view.host.showConversationSettings(view.key, view.info.name ?? "") }
                IconButton { display: AbstractButton.TextBesideIcon; text: qsTr("Logs"); icon.name: "view-history"; onClicked: view.host.logsRequested(view.info.logKey) }
                IconButton { objectName: "reportChannel"; visible: view.kind === "channel"; text: qsTr("Report…"); icon.name: "dialog-warning"; onClicked: view.host.reportUser("", view.key) }
                IconButton {
                    display: AbstractButton.TextBesideIcon
                    visible: view.narrow
                    text: view.kind === "channel" ? qsTr("%n member(s)", "", view.members?.count ?? 0) : qsTr("Friends")
                    icon.name: "group"
                    checkable: true
                    checked: userDrawer.opened
                    onClicked: userDrawer.open()
                }
                KeyComboBox {
                    visible: view.kind === "channel"
                    enabled: view.info.serverMode === "both"
                    textRole: "text"
                    valueRole: "value"
                    model: [{ value: "both", text: qsTr("Chat/Ads") }, { value: "chat", text: qsTr("Chat") }, { value: "ads", text: qsTr("Ads") }]
                    currentIndex: Math.max(0, indexOfValue(enabled ? view.info.viewMode : view.info.serverMode))
                    onActivated: view.client.setView(view.key, currentValue)
                }
            }
            Item {
                id: about
                readonly property string bbcode: view.kind === "private" ? (view.partner.statusMessage ?? "") : (view.info.description ?? "")
                property bool expanded: false
                Connections { target: view; function onKeyChanged() { about.expanded = false } }
                visible: expanded && bbcode !== ""
                Layout.fillWidth: true
                Layout.leftMargin: 6
                Layout.rightMargin: 6
                implicitHeight: aboutText.contentHeight
                BBText {
                    id: aboutText
                    width: parent.width
                    font.pointSize: Colors.basePt * 0.92
                    opacity: 0.85
                    source: about.bbcode
                    renderer: view.client
                    host: view.host
                    conversation: view.key
                }
            }
            Label {
                visible: view.memo !== ""
                Layout.fillWidth: true
                Layout.leftMargin: 6
                Layout.rightMargin: 6
                textFormat: Text.PlainText
                text: qsTr("Memo: %1").arg(view.memo)
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                opacity: 0.85
            }
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: palette.mid }

            RowLayout {
                id: filterBar
                visible: false
                Layout.fillWidth: true
                Layout.margins: 4
                TextField {
                    id: filterField
                    Layout.fillWidth: true
                    placeholderText: qsTr("Filter messages")
                    onTextChanged: filterTimer.restart()
                    Keys.onEscapePressed: view.hideFilter()
                }
                IconButton { icon.name: "window-close"; text: qsTr("Close filter"); onClicked: view.hideFilter() }
                Timer { id: filterTimer; interval: 300; onTriggered: view.client.setMessageFilter(view.key, filterField.text) }
            }

            Rectangle {
                id: adsStrip
                objectName: "adsstrip"
                visible: view.kind === "channel" && view.info.adsExpires !== undefined
                Layout.fillWidth: true
                implicitHeight: adsLabel.implicitHeight + 8
                color: Qt.alpha(palette.highlight, 0.1)
                property double now: Date.now()
                Timer { running: adsStrip.visible && view.visible; interval: 1000; repeat: true; triggeredOnStart: true; onTriggered: adsStrip.now = Date.now() }
                Label {
                    id: adsLabel
                    x: 6
                    y: 4
                    width: parent.width - 12
                    elide: Text.ElideRight
                    text: (view.info.adsStarted ? qsTr("Auto-posting ads: next in %1 · stops in %2") : qsTr("Auto-posting ads: first in %1 · stops in %2"))
                        .arg(Colors.span((view.info.adsNext ?? 0) - adsStrip.now)).arg(Colors.span((view.info.adsExpires ?? 0) - adsStrip.now))
                }
                TapHandler { objectName: "adsstriptap"; onTapped: view.host.showPostAds("") }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
            }

            Splitter {
                id: composerSplit
                locked: composer.auto
                orientation: Qt.Vertical
                Layout.fillWidth: true
                Layout.fillHeight: true
                onResizingChanged: if (!resizing) {
                    client.setSetting("input_height", Math.round(composer.height))
                    composer.SplitView.preferredHeight = Qt.binding(() => composer.wantedHeight)
                }

                ScrollArea {
                    id: messageArea
                    SplitView.fillHeight: true
                    background: Rectangle { color: palette.window }
                    ListView {
                        id: messageList
                        clip: true
                        model: view.messages
                        // Now, not later: on Wayland a frame can come first.
                        onModelChanged: if (model) { unseen = 0; toNewest() }
                        /// Following the newest message. Only the user's scrolling (wheel, scroll
                        /// bar, keys, flick) stops or resumes it; the view also moves as messages
                        /// arrive, grow or get replaced, which never does.
                        property bool stick: true
                        property bool following: false
                        property double userScrolled: 0
                        function atEnd() { return contentY + height >= originY + contentHeight - 1 }
                        function follow() {
                            if (!stick || atEnd() || userScrolling()) return
                            following = true
                            positionViewAtEnd()
                            following = false
                        }
                        // follow() waits out the user's own scrolling, which left End unlocking the
                        // following without scrolling.
                        function toNewest() {
                            stick = true
                            userScrolled = 0
                            following = true
                            positionViewAtEnd()
                            following = false
                            // Rows laid out on the way (estimated heights) leave it short.
                            Qt.callLater(follow)
                        }
                        // The style's smooth wheel scrolling goes on after the last notch and
                        // doesn't count as Flickable movement.
                        function userScrolling() {
                            return (overMessages.hovered && Desktop.msSinceWheel() < 400) || messageArea.ScrollBar.vertical.pressed
                                || moving || Date.now() - userScrolled < 400
                        }
                        function judge() { stick = atEnd() }
                        HoverHandler { id: overMessages }
                        onContentYChanged: {
                            if (following) return
                            if (userScrolling()) Qt.callLater(judge)
                            else if (stick) Qt.callLater(follow)
                        }
                        onContentHeightChanged: if (stick && model) Qt.callLater(follow)
                        // At once: headers differ in height, a later follow drew a frame short.
                        onHeightChanged: if (stick) follow()
                        // Also on new rows: with a full buffer a new message drops the oldest in
                        // the same update and the content height may not change.
                        Connections {
                            target: view.messages
                            function onRowsInserted(parent, first, last) {
                                if (messageList.stick) Qt.callLater(messageList.follow)
                                else messageList.unseen += last - first + 1
                            }
                            function onModelReset() { if (messageList.stick) Qt.callLater(messageList.follow) }
                        }
                        property int unseen: 0
                        onStickChanged: if (stick) unseen = 0
                        PushButton {
                            parent: messageList
                            visible: !messageList.stick
                            focusPolicy: Qt.NoFocus
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            anchors.margins: 12
                            text: messageList.unseen > 0 ? qsTr("↓ %n new", "", messageList.unseen) : qsTr("↓ Newest")
                            onClicked: messageList.toNewest()
                        }
                        MessageSelection { id: messageSelection; list: messageList; line: Component { MessageLine { required property string rank; property bool pending; rankName: rank; renderer: view.client } } }
                        Keys.onPressed: (event) => {
                            const copy = Colors.copyKey(event)
                            if (copy) {
                                messageSelection.copy(copy === "bbcode")
                                event.accepted = true
                            } else if (event.modifiers === Qt.NoModifier && view.scrollKeys.includes(event.key)) {
                                view.scrollMessages(event.key)
                                event.accepted = true
                            } else if (event.text.length > 0 && event.text >= " " && event.key !== Qt.Key_Delete && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))) {
                                input.forceActiveFocus()
                                input.insert(input.cursorPosition, event.text)
                                event.accepted = true
                            }
                        }
                        delegate: MessageLine {
                            clipAds: true
                            lastRead: view.lastRead
                            showPortrait: view.host.portraitInMessage && view.kind !== "console"
                            shaded: view.kind === "console"
                            renderer: view.client
                            host: view.host
                            conversation: view.key
                            selection: messageSelection
                            required property string rank
                            rankName: rank
                            required property bool pending
                            dimmed: pending
                            expanded: view.expandedAds.includes(view.key + " " + seq)
                            onExpandRequested: view.expandedAds = view.expandedAds.concat([view.key + " " + seq])
                        }
                    }
                }

                ColumnLayout {
                    id: composer
                    spacing: 0
                    readonly property bool auto: view.host.client.settings.input_grows !== false
                    readonly property real wantedHeight: {
                        if (!auto) return view.host.inputHeight
                        const max = view.height / 2
                        const above = editor.y + editor.Layout.margins + input.topPadding + input.bottomPadding
                        // Whole pixels, up: a box a fraction short of its text gets a scroll bar.
                        return Math.min(max, Math.ceil(above + Math.max(input.contentHeight, 3 * inputMetrics.lineSpacing)))
                    }
                    SplitView.preferredHeight: wantedHeight
                    // At most the maximum: a wrapped toolbar in a small window could ask for more.
                    SplitView.minimumHeight: Math.min(implicitHeight, SplitView.maximumHeight)
                    SplitView.maximumHeight: auto ? view.height / 2 : view.height * 0.7

                    Rectangle {
                        readonly property string error: view.info.error ?? ""
                        visible: error !== "" || (view.info.info ?? "") !== ""
                        color: Qt.alpha(error ? Colors.negative : palette.highlight, 0.15)
                        border.color: error ? Colors.negative : palette.highlight
                        Layout.fillWidth: true
                        Layout.margins: 4
                        implicitHeight: infoRow.implicitHeight + 8
                        RowLayout {
                            id: infoRow
                            anchors.fill: parent
                            anchors.margins: 4
                            Label {
                                textFormat: Text.PlainText
                                text: parent.parent.error || (view.info.info ?? "")
                                wrapMode: Text.Wrap
                                Layout.fillWidth: true
                            }
                            IconButton {
                                icon.name: "window-close"
                                text: qsTr("Close")
                                Layout.alignment: Qt.AlignTop
                                onClicked: view.client.dismissInfo(view.key)
                            }
                        }
                    }

                    Label {
                        readonly property string typing: view.kind === "private" ? view.info.typing ?? "" : ""
                        visible: text !== ""
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        Layout.topMargin: 4
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        text: typing === "typing" ? qsTr("%1 is typing…").arg(view.info.name) : typing === "paused" ? qsTr("%1 stopped typing").arg(view.info.name) : ""
                        opacity: 0.7
                        font.pointSize: Colors.basePt * 0.9
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        Layout.topMargin: 4
                        Avatar {
                            name: view.client.character
                            size: 24
                            visible: view.host.portraitNearInput && view.kind !== "console"
                            Layout.alignment: Qt.AlignTop
                            HoverHandler { cursorShape: Qt.PointingHandCursor }
                            TapHandler { onTapped: view.host.openProfile(view.client.character) }
                        }
                        Item {
                            id: toolbarSlot
                            implicitHeight: editor.toolbar.implicitHeight
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                        }
                        Label {
                            id: counter
                            readonly property int max: (view.sendingAd ? view.info.adMax : view.info.chatMax) ?? 0
                            readonly property int used: view.host.utf8Length(input.text)
                            Layout.alignment: Qt.AlignTop
                            Layout.preferredHeight: sendButton.height
                            verticalAlignment: Text.AlignVCenter
                            visible: max > 0
                            text: used + " / " + max
                            color: used > max ? Colors.negative : palette.text
                            opacity: 0.6
                            font.pointSize: Colors.basePt * 0.8
                        }
                        KeyComboBox {
                            Layout.alignment: Qt.AlignTop
                            visible: view.canAd
                            enabled: !view.adOnly
                            model: [qsTr("Chat"), qsTr("Ad")]
                            currentIndex: view.sendingAd ? 1 : 0
                            // As wide as its longest choice: KDE's style otherwise sizes the box
                            // for a default text width.
                            implicitContentWidthPolicy: ComboBox.WidestText
                            Layout.preferredWidth: implicitContentWidth + leftPadding + rightPadding + implicitHeight // + the arrow
                            onActivated: view.adToggle = currentIndex === 1
                        }
                        PushButton { id: sendButton; text: qsTr("Send"); enabled: input.text.trim() !== ""; Layout.alignment: Qt.AlignTop; onClicked: view.sendInput() }
                    }

                    Label {
                        readonly property var lines: input.text.split("\n")
                        parent: editor.toolbar.flow
                        visible: lines.length > 1 && /^\s*(\[eicon\][^\[]*\[\/eicon\]\s*)+$/i.test(lines[0]) && /^\s*\[eicon\]/i.test(lines[1])
                        height: editor.toolbar.rowHeight // qmllint disable Quick.layout-positioning
                        verticalAlignment: Text.AlignVCenter
                        leftPadding: 6
                        rightPadding: 6
                        text: qsTr("Your collage's first row will sit beside your name in chat.")
                        opacity: 0.7
                        font.pointSize: Colors.basePt * 0.9
                    }

                    Label {
                        id: cooldown
                        parent: editor.toolbar.flow
                        property double now: Date.now()
                        readonly property double remaining: (view.info.nextAd ?? 0) - now
                        visible: view.sendingAd && remaining > 0
                        height: editor.toolbar.rowHeight // qmllint disable Quick.layout-positioning
                        verticalAlignment: Text.AlignVCenter
                        leftPadding: 6
                        rightPadding: 6
                        text: qsTr("You can post another ad in %1m %2s").arg(Math.floor(remaining / 60000)).arg(Math.floor(remaining / 1000) % 60)
                        opacity: 0.7
                        font.pointSize: Colors.basePt * 0.9
                        Timer { running: cooldown.visible; interval: 1000; repeat: true; triggeredOnStart: true; onTriggered: cooldown.now = Date.now() }
                    }

                    BBEditor {
                        id: editor
                        client: view.client
                        host: view.host
                        conversation: view.key
                        toolbarHost: toolbarSlot
                        previews: true
                        fills: true
                        swallowTab: true
                        formatted: view.kind !== "console"
                        Layout.margins: 6
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        placeholderText: view.kind === "console" ? qsTr("Commands only (/command)") : ""
                        tint: view.sendingAd ? Colors.ad(palette) : "transparent"
                        onKeyPressed: (event) => {
                            const sends = {"enter": Qt.NoModifier, "shift": Qt.ShiftModifier, "ctrl": Qt.ControlModifier}[view.host.client.settings.send_key] ?? Qt.NoModifier
                            const isEnter = event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                            if (isEnter && (event.modifiers & ~Qt.KeypadModifier) === sends) {
                                view.sendInput(); event.accepted = true
                            } else if ((event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown) && event.modifiers === Qt.NoModifier) {
                                view.scrollMessages(event.key); event.accepted = true
                            } else if (event.key === Qt.Key_Up && event.modifiers === Qt.NoModifier && input.text === "") {
                                input.text = view.lastSent; input.cursorPosition = input.text.length; event.accepted = true
                            }
                        }
                        FontMetrics { id: inputMetrics; font: editor.input.font }
                        Connections {
                            target: editor.input
                            function onTextChanged() {
                                if (input.text === view.lastText) return
                                view.lastText = input.text
                                if (view.restoring) return   // restoring a draft isn't typing
                                view.client.typed(view.key, input.text)
                                draftTimer.restart()
                            }
                        }
                    }
                }
            }
        }

        Item {
            id: dock
            visible: !view.narrow
            SplitView.preferredWidth: view.host.userListWidth
        }
    }

    Drawer {
        id: userDrawer
        palette: ApplicationWindow.window?.palette ?? undefined
        parent: Overlay.overlay
        edge: Qt.RightEdge
        width: Math.min(260, view.width)
        height: parent.height
        padding: 0
        contentItem: Item { id: drawerContent }
    }

    ColumnLayout {
        id: users
        parent: view.narrow ? drawerContent : dock
        anchors.fill: parent
        spacing: 0
        readonly property bool membersShown: view.kind === "channel" && view.host.userListTab === "members"
        TabBar {
            visible: view.kind === "channel"
            Layout.fillWidth: true
            currentIndex: users.membersShown ? 1 : 0
            AppTabButton { text: qsTr("Friends"); onClicked: view.host.userListTab = "friends" }
            AppTabButton { text: qsTr("Members"); onClicked: view.host.userListTab = "members" }
        }
        ScrollArea {
            visible: !users.membersShown
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: friendList
                clip: true
                activeFocusOnTab: true
                Keys.onPressed: (event) => view.scrollList(friendList, event)
                model: view.host.friends
                section.property: "group"
                section.delegate: Label { required property string section; text: section; font.bold: true; padding: 6; opacity: 0.7 }
                delegate: Person { rank: "" }
            }
        }
        TextField {
            id: memberFilter
            visible: users.membersShown
            Layout.fillWidth: true
            Layout.margins: 4
            placeholderText: qsTr("Filter by name")
            onTextChanged: view.client.setMemberView(view.key, text, view.byStatus)
        }
        RowLayout {
            visible: users.membersShown
            Label { text: qsTr("%n member(s)", "", view.members?.count ?? 0); elide: Text.ElideRight; padding: 6; opacity: 0.7; Layout.fillWidth: true }
            ToolButton {
                text: view.byStatus ? qsTr("Status") : qsTr("Rank")
                icon.source: Desktop.ownIcon("arrow-down-wide-short", String(palette.buttonText))
                ToolTip.visible: hovered
                ToolTip.text: qsTr("Sort by")
                onClicked: { view.byStatus = !view.byStatus; view.client.setMemberView(view.key, memberFilter.text, view.byStatus) }
            }
        }
        ScrollArea {
            visible: users.membersShown
            Layout.fillWidth: true
            Layout.fillHeight: true
            ListView {
                id: memberList
                clip: true
                activeFocusOnTab: true
                Keys.onPressed: (event) => view.scrollList(memberList, event)
                model: view.members
                delegate: Person {}
            }
        }
    }

    component Person: ItemDelegate {
        id: person
        required property string name
        Accessible.name: name
        required property string rank
        required property string gender
        required property string status
        width: ListView.view.width
        // The style's padding would otherwise push the name to the bottom of a fixed-height row.
        height: 26
        topPadding: 0
        bottomPadding: 0
        topInset: 0; bottomInset: 0; leftInset: 0; rightInset: 0
        background: Rectangle { color: person.hovered ? Qt.tint(palette.base, Qt.alpha(palette.highlight, 0.2)) : "transparent" }
        onClicked: { ListView.view.forceActiveFocus(); view.host.userClicked(name, view.key) }
        onHoveredChanged: view.client.hoverName(hovered ? name : "")
        TapHandler { acceptedButtons: Qt.RightButton; onTapped: view.host.userMenuFor(person.name, view.key) }
        contentItem: RowLayout {
            StatusIcon { status: person.status }
            Image {
                visible: person.rank !== ""
                source: Colors.rankIcon(person.rank)
                sourceSize: Qt.size(14, 14)
                Layout.preferredWidth: 14
                Layout.preferredHeight: 14
                HoverHandler { id: rankHover }
                ToolTip.visible: rankHover.hovered
                ToolTip.text: Colors.rankLabel(person.rank)
            }
            Label { textFormat: Text.PlainText; text: person.name; font.bold: true; color: Colors.gender(person.gender); Layout.fillWidth: true; elide: Text.ElideRight }
        }
    }
}
