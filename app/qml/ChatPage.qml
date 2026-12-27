import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Controls.impl
import fcq

Item {
    id: page
    required property var client
    required property var conversations
    required property var channels
    required property var friends
    property string userListTab: "members"
    signal logsRequested(string key)
    required property var settingsDialog

    // Server limits are in UTF-8 bytes.
    function utf8Length(s) {
        let n = 0
        for (const ch of s) { const c = ch.codePointAt(0); n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4 }
        return n
    }

    readonly property bool showAvatars: client.settings.show_avatars !== false
    readonly property bool portraitInMessage: showAvatars && client.settings.show_avatar_in_message !== false
    readonly property bool portraitNearInput: showAvatars && client.settings.show_avatar_near_input !== false
    readonly property int runningCampaigns: client.runningCampaigns
    signal logoutRequested()
    readonly property real fontSize: lineMetrics.height
    FontMetrics { id: lineMetrics; font: Qt.application.font }
    readonly property real inputHeight: client.settings.input_height || 140
    readonly property real userListWidth: client.settings.user_list_width || 200

    function userClicked(name, key) {
        userMenuItem?.close()
        if (client.settings.click_opens_message === true) client.openPrivate(name)
        else openProfile(name)
    }
    function userMenuFor(name, key, from) { const menu = userMenuItem.get(); menu.parent = from?.Overlay.overlay ?? page; menu.show(name, key) }
    function openProfile(name) { profileScreen.show(page, name) }
    function reportUser(name, key) { reportDialog.openFor(key, name) }
    function showAdLog(name) { adLog.openFor(name) }
    function showSharedChannels(name) { sharedChannels.openFor(name) }
    function showError(text) { errorPopup.text = text; errorPopup.open() }
    function copy(text) { Clipboard.setText(text) }
    function clipboardText() { return Clipboard.text() }
    function pickEicon(insert) { eiconPicker.openFor(insert) }
    function openMessagePrompt() { messagePrompt.open() }
    function openChannelBrowser() { client.requestChannels(); browser.open() }
    function showConversationSettings(key, name) { conversationSettings.openFor(key, name) }
    function stepConversation(by) {
        const n = conversations.count
        let at = 0
        while (at < n && conversations.get(at, "key") !== client.selected) ++at
        if (n) client.select(conversations.get((at % n + by + n) % n, "key"))
    }
    Shortcut { sequence: "Alt+Up"; enabled: page.visible; onActivated: page.stepConversation(-1) }
    Shortcut { sequence: "Alt+Down"; enabled: page.visible; onActivated: page.stepConversation(1) }
    function showAdLibrary() { adLibrary.openNow() }
    function showPostAds(channel) { postAds.openFor(channel) }

    function linkClicked(link) {
        userMenuItem?.close()
        if (link.startsWith("channel:")) client.openChannel(link.slice(8))
        else if (/^https?:\/\//i.test(link)) Qt.openUrlExternally(link)
        else if (!link.startsWith("eicon:")) showError(qsTr("Not an HTTP(S) link."))
    }
    function linkMenuFor(link, from) {
        const eicon = link.startsWith("eicon:")
        const menu = eicon ? eiconMenuItem.get() : linkMenuItem.get()
        menu.parent = from?.Overlay.overlay ?? page
        if (eicon) menu.show(link.slice(6), from?.collage?.()); else { menu.link = link; menu.host = from?.host ?? page; menu.from = from; menu.openAtPointer() }
    }
    // Over the user menu the page sees no pointer moves, so the text reports them (a preview goes
    // when the pointer leaves its link). Elsewhere the text's position is stale when it scrolls
    // under a still pointer, which would read as a move.
    function linkHover(link, scenePos, from) {
        if (scenePos && userMenuOpen) preview.pointerMoved(scenePos)
        hoveredLink = link
        client.hoverName(link.startsWith("user:") ? Colors.userOf(link) : "")
        previewHover(link, from, userMenuOpen)
    }
    function previewHover(link, from, force) {
        if (/^https?:\/\//i.test(link)) preview.show(link, from?.Overlay.overlay); else preview.dismiss(force)
    }
    property string hoveredLink: ""
    function linkPin(link, from) { preview.togglePin(link, from?.Overlay.overlay) }
    function previewOff(from) { if (preview.parent === from?.Overlay.overlay) preview.hide() }

    Connections {
        target: client
        function onSelectedChanged() { preview.dismiss(true) }
        function onLoggingOut() {
            if (profileScreen.chatPage === page) profileScreen.forget()
            preview.hide()
            for (const p of [eiconPicker, settingsDialog, statusDialog, recentDialog, searchDialog, adLibrary, postAds, conversationSettings, browser, reportDialog, adLog, sharedChannels, messagePrompt, userMenuItem, linkMenuItem, eiconMenuItem, accountMenuItem]) p?.close()
        }
    }

    Splitter {
        anchors.fill: parent
        onResizingChanged: if (!resizing) {
            client.setSetting("sidebar_width", Math.round(sidebar.width))
            sidebar.SplitView.preferredWidth = Qt.binding(() => client.settings.sidebar_width || 250)
        }

        ColumnLayout {
            id: sidebar
            SplitView.preferredWidth: client.settings.sidebar_width || 250
            SplitView.minimumWidth: 180
            clip: true
            spacing: 4

            ToolButton {
                id: accountButton
                objectName: "accountButton"
                Layout.fillWidth: true
                Layout.margins: 6
                Accessible.name: client.character
                property double now: Date.now()
                onHoveredChanged: now = Date.now()
                ToolTip.text: [client.ownStatusResetAt > 0 ? qsTr("Resets to Online in %1").arg(Colors.span(client.ownStatusResetAt - now)) : "",
                               page.runningCampaigns > 0 ? qsTr("Posting ads in %n channel(s)", "", page.runningCampaigns) : ""].filter(t => t).join("\n")
                ToolTip.visible: hovered && ToolTip.text !== ""
                onClicked: accountMenuItem.get().popup(accountButton, 0, accountButton.height)
                contentItem: RowLayout {
                    spacing: 8
                    Avatar { name: client.character; size: 32; visible: page.showAvatars }
                    ColumnLayout {
                        spacing: 2
                        Layout.fillWidth: true
                        Label {
                            textFormat: Text.PlainText
                            text: client.character
                            font.bold: true
                            color: client.ownNameColor || palette.text
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                        }
                        RowLayout {
                            spacing: 4
                            StatusIcon { status: client.ownStatus }
                            Label { text: Colors.statusLabel(client.ownStatus) }
                            Image {
                                objectName: "postingAds"
                                visible: page.runningCampaigns > 0
                                readonly property real pixelRatio: Window.window?.devicePixelRatio ?? 1
                                sourceSize: Qt.size(16 * pixelRatio, 16 * pixelRatio)
                                Layout.preferredWidth: 16
                                Layout.preferredHeight: 16
                                source: Desktop.ownIcon("rectangle-ad", String(Colors.positive))
                            }
                        }
                    }
                }
            }
            Label {
                readonly property bool down: client.phase === "closed" || client.phase === "stopped"
                Layout.leftMargin: 6
                visible: client.phase !== "connected"
                textFormat: Text.PlainText
                text: down ? (client.error ? qsTr("Disconnected: %1").arg(client.error) : qsTr("Disconnected"))
                    : client.phase === "reconnecting" ? qsTr("Reconnecting…") : qsTr("Connecting…")
                color: down ? Colors.negative : Colors.neutral
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
            PushButton {
                Layout.leftMargin: 6
                visible: client.phase === "stopped"
                text: qsTr("Reconnect")
                icon.name: "view-refresh"
                onClicked: client.reconnect()
            }

            ScrollArea {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.margins: 6
                Layout.topMargin: 0
                padding: 1
                background: Rectangle { color: palette.base; border.color: palette.mid }
                ListView {
                    id: sidebarList
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: page.conversations
                    delegate: ConversationRow {}
                    property string dragKey: ""
                    property string dropKey: ""
                    property bool dropAfter: false
                    property real dropY: 0
                    function dropAt(dragged, y) {
                        dropKey = ""
                        for (let i = 0; i < count; ++i) {
                            const c = itemAtIndex(i)
                            if (c && c.kind === dragged.kind && y >= c.y && y < c.y + c.height) {
                                dropKey = c.key
                                dropAfter = c.y > dragged.y
                                dropY = dropAfter ? c.y + c.height - 1 : c.y - 1
                                return
                            }
                        }
                    }
                    Rectangle {
                        parent: sidebarList.contentItem
                        z: 2
                        visible: sidebarList.dropKey !== "" && sidebarList.dropKey !== sidebarList.dragKey
                        width: sidebarList.width
                        height: 2
                        y: sidebarList.dropY
                        color: palette.highlight
                    }
                    footer: Column {
                        width: sidebarList.width
                        height: visible ? implicitHeight : 0
                        visible: sidebarList.count > 0 && page.conversations.get(sidebarList.count - 1, "kind") !== "channel"
                        RecentLink { visible: sidebarList.count === 1 }
                        Item { width: 1; height: 8; visible: !sidebarList.hasPrivate }
                        SideLink { width: parent.width; text: qsTr("Private Messages"); ownIcon: "comment"; heading: true; visible: !sidebarList.hasPrivate; tip: qsTr("Message a character"); onClicked: page.openMessagePrompt() }
                        Item { width: 1; height: 8; visible: sidebarList.hasPrivate }
                        SideLink { width: parent.width; text: qsTr("Channels"); icon: "view-list-details"; heading: true; tip: qsTr("Browse channels"); onClicked: page.openChannelBrowser() }
                    }
                    readonly property bool hasPrivate: count > 1 && page.conversations.get(1, "kind") === "private"
                    section.property: "kind"
                    section.delegate: Item {
                        id: sectionHead
                        required property string section
                        width: ListView.view.width
                        height: section === "console" ? 0 : heads.implicitHeight
                        clip: true
                        Column {
                            id: heads
                            width: parent.width
                            RecentLink { visible: sidebarList.count > 1 && page.conversations.get(1, "kind") === sectionHead.section }
                            Item { width: 1; height: 8; visible: sectionHead.section === "private" || !sidebarList.hasPrivate }
                            SideLink { width: parent.width; text: qsTr("Private Messages"); ownIcon: "comment"; heading: true; visible: sectionHead.section === "private" || !sidebarList.hasPrivate; tip: qsTr("Message a character"); onClicked: page.openMessagePrompt() }
                            Item { width: 1; height: 8; visible: sectionHead.section === "channel" }
                            SideLink {
                                width: parent.width
                                text: qsTr("Channels")
                                icon: "view-list-details"
                                heading: true
                                visible: sectionHead.section === "channel"
                                tip: qsTr("Browse channels")
                                onClicked: page.openChannelBrowser()
                            }
                        }
                    }
                }
            }
        }

        // One view for all conversations, showing the selected one's models (a view per
        // conversation held ~8 MB of controls).
        Item {
            SplitView.fillWidth: true
            ConversationView {
                id: conversationView
                anchors.fill: parent
                conversation: page.models(client.selected, conversationModels.count)
                visible: conversation !== null
                client: page.client
                host: page
            }
        }
    }

    Instantiator {
        id: conversationModels
        model: page.conversations
        delegate: QtObject {
            required property string key
            required property string kind
            readonly property RowModel messages: RowModel { roles: Desktop.roles("messages") }
            readonly property RowModel members: RowModel { roles: Desktop.roles("members") }
            Component.onCompleted: page.client.bindConversation(key, messages, members)
            Component.onDestruction: page.client?.unbindConversation(key)
        }
    }
    function models(key, count) {
        for (let i = 0; i < count; ++i) if (conversationModels.objectAt(i)?.key === key) return conversationModels.objectAt(i)
        return null
    }

    ToolTip {
        id: errorPopup
        timeout: 4000
        x: 10
        y: page.height - 120
        contentItem: Text { text: errorPopup.text; textFormat: Text.PlainText; color: palette.toolTipText; wrapMode: Text.Wrap }
    }

    LinkPreview {
        id: preview
        parent: page.Overlay.overlay
        topOf: overlay => overlay === page.Overlay.overlay ? page.mapToItem(overlay, 0, 0).y : 0
        client: page.client
        active: client.settings.link_preview !== false
        volume: client.settings.link_preview_volume ?? 0
    }
    LinkStatus { link: page.hoveredLink }
    Lazy { id: reportDialog; host: page; component: Component { ReportDialog { client: page.client; host: page } } }
    Lazy { id: adLog; host: page; component: Component { AdLogDialog { client: page.client; host: page } } }
    Lazy {
        id: messagePrompt
        host: page
        component: Component {
            AppDialog {
                id: prompt
                objectName: "message"
                client: page.client
                readonly property string name: nameField.text.trim()
                readonly property bool valid: /^[A-Za-z0-9_ -]{1,20}$/.test(name)
                width: 320
                title: qsTr("Message a Character")
                standardButtons: Dialog.Ok | Dialog.Cancel
                onAboutToShow: nameField.clear()
                onOpened: nameField.forceActiveFocus()
                onAccepted: client.openPrivate(name)
                // Not a Binding: its target was read before the button existed (OK stayed enabled).
                Component.onCompleted: standardButton(Dialog.Ok).enabled = Qt.binding(() => prompt.valid)
                TextField {
                    id: nameField
                    width: parent.width
                    placeholderText: qsTr("Character name")
                    onAccepted: if (prompt.valid) prompt.accept()
                }
            }
        }
    }
    Lazy { id: sharedChannels; host: page; component: Component { SharedChannelsDialog { client: page.client } } }
    ProfileScreen { id: ownProfile; client: page.client; chatPage: page }
    readonly property var profileScreen: ownProfile.separate ? ApplicationWindow.window.sharedProfile : ownProfile
    Lazy { id: eiconPicker; host: page; component: Component { EiconPicker { client: page.client; animate: page.client.settings.animated_eicons !== false } } }
    Lazy { id: browser; host: page; component: Component { ChannelBrowser { client: page.client; channels: page.channels; conversations: page.conversations } } }
    Lazy { id: statusDialog; host: page; component: Component { StatusDialog { client: page.client; host: page } } }
    Lazy { id: recentDialog; host: page; component: Component { RecentDialog { client: page.client; host: page; showAvatars: page.showAvatars } } }
    Lazy { id: searchDialog; host: page; component: Component { SearchDialog { client: page.client; host: page } } }
    Lazy { id: conversationSettings; host: page; component: Component { ConversationSettingsDialog { client: page.client } } }
    Lazy { id: adLibrary; host: page; component: Component { AdLibraryDialog { client: page.client; host: page } } }
    Lazy { id: postAds; host: page; component: Component { PostAdsDialog { client: page.client; host: page } } }

    component SideIcon: Item {
        id: sideIcon
        property string name: ""
        property string own: ""
        property color tint: palette.text
        readonly property bool shown: own !== "" || (name !== "" && Desktop.hasIcon(name))
        implicitWidth: shown ? 20 : 0
        implicitHeight: shown ? 20 : 0
        visible: shown
        IconImage {
            anchors.centerIn: parent
            width: iconMetrics.height
            height: width
            sourceSize: Qt.size(width, height)
            name: sideIcon.own ? "" : sideIcon.name
            source: sideIcon.own ? Desktop.ownIcon(sideIcon.own, String(sideIcon.tint)) : ""
            color: sideIcon.own ? "transparent" : sideIcon.tint
        }
        FontMetrics { id: iconMetrics }
    }

    readonly property color bandColor: Qt.tint(palette.window, Qt.alpha(palette.text, 0.08))

    component SideLink: Label {
        id: link
        property bool clickable: true
        property string tip: ""
        property string icon: ""
        property string ownIcon: ""
        property bool heading: false
        signal clicked()
        color: palette.text     // on the list's view background
        opacity: heading ? 1 : 0.7
        font.bold: heading
        font.pointSize: heading ? Qt.application.font.pointSize * 1.1 : Qt.application.font.pointSize
        background: Rectangle { visible: link.heading; color: page.bandColor }
        leftPadding: sideLinkIcon.shown ? 36 : 6
        SideIcon { id: sideLinkIcon; name: link.icon; own: link.ownIcon; x: 10; y: link.topPadding + (link.height - link.topPadding - link.bottomPadding - height) / 2 }
        topPadding: heading ? 5 : 6
        bottomPadding: heading ? 5 : 2
        font.underline: clickable && linkHover.hovered
        ToolTip.visible: tip !== "" && linkHover.hovered
        ToolTip.text: tip
        HoverHandler { id: linkHover; cursorShape: link.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor }
        TapHandler { enabled: link.clickable; onTapped: link.clicked() }
    }

    component RecentLink: SideLink {
        width: sidebarList.width
        text: qsTr("Recent…")
        icon: "document-open-recent"
        onClicked: recentDialog.openNow()
    }

    component ConversationRow: ItemDelegate {
        id: row
        required property string key
        required property string name
        Accessible.name: name
        required property string kind
        required property int unread
        required property bool pinned
        required property string typing
        required property string status
        width: ListView.view.width
        highlighted: key === client.selected
        onClicked: client.select(key)
        required property bool awaiting
        required property bool campaign
        readonly property bool offline: kind === "private" && status === "offline"
        // Own background so hover reads the same under every style.
        readonly property color baseColor: kind === "console" ? page.bandColor : palette.base
        readonly property color hoverColor: Qt.tint(baseColor, Qt.alpha(palette.highlight, 0.2))
        readonly property color unreadColor: Qt.tint(baseColor, Qt.alpha(unread === 2 ? Colors.positive : palette.highlight, hovered ? 0.3 : 0.2))
        readonly property color rowColor: highlighted ? palette.highlight : unread > 0 ? unreadColor : hovered ? hoverColor : baseColor
        topInset: 0; bottomInset: 0; leftInset: 0; rightInset: 0
        // KDE's style pads rows 10 px above and 4 below. With our full-row background the content
        // has to be centred.
        topPadding: 7; bottomPadding: 7
        background: Rectangle { color: row.rowColor }
        z: drag.active ? 1 : 0
        transform: Translate { y: drag.active ? drag.activeTranslation.y : 0 }
        Rectangle { visible: drag.active; anchors.fill: parent; z: -2; color: palette.base; border.color: palette.highlight }
        Rectangle {
            visible: row.unread > 0 && !drag.active
            width: 3
            height: parent.height
            z: 1
            color: row.unread === 2 ? Colors.positive : row.highlighted ? palette.highlightedText : palette.highlight
        }
        DragHandler {
            id: drag
            enabled: row.kind !== "console"
            target: null
            xAxis.enabled: false
            onActiveTranslationChanged: if (active) sidebarList.dropAt(row, row.y + row.height / 2 + activeTranslation.y)
            onActiveChanged: {
                if (active) { sidebarList.dragKey = row.key; return }
                const to = sidebarList.dropKey
                sidebarList.dragKey = ""
                sidebarList.dropKey = ""
                if (to && to !== row.key) client.moveConversation(row.key, to)
            }
        }
        TapHandler { acceptedButtons: Qt.MiddleButton; enabled: row.kind !== "console"; onTapped: client.close(row.key) }
        TapHandler { acceptedButtons: Qt.RightButton; enabled: row.kind === "private"; onTapped: page.userMenuFor(row.name, row.key) }
        contentItem: RowLayout {
            Item {
                id: face
                readonly property bool typing: row.kind === "private" && (row.typing === "typing" || row.typing === "paused")
                readonly property string badge: typing ? "pencil" : row.pinned ? "thumbtack" : ""
                readonly property bool bare: row.kind === "private" && (!page.showAvatars || typing)
                readonly property color ink: row.highlighted ? palette.highlightedText : palette.text
                visible: row.kind !== "console"
                implicitWidth: 20
                implicitHeight: 20
                SideIcon {
                    anchors.centerIn: parent
                    own: row.kind === "channel" ? "hashtag" : ""
                    tint: row.highlighted ? palette.highlightedText : row.unread === 2 ? Colors.positive : row.unread > 0 ? palette.highlight : palette.text
                }
                Avatar {
                    visible: row.kind === "private" && page.showAvatars && !face.typing
                    name: row.name
                    size: 20
                    opacity: row.offline ? 0.5 : 1
                }
                Rectangle {
                    visible: face.badge !== ""
                    readonly property real side: face.bare ? 20 : 15
                    width: side
                    height: side
                    radius: side / 2
                    color: face.bare ? "transparent" : row.rowColor
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: face.bare ? 0 : -5
                    Image {
                        anchors.centerIn: parent
                        readonly property real side: face.bare ? 18 : 11
                        source: face.badge ? Desktop.ownIcon(face.badge, String(face.ink)) : ""
                        sourceSize: Qt.size(side, side)
                        opacity: row.typing === "paused" && face.typing ? 0.5 : 1
                    }
                }
            }
            StatusIcon {
                visible: row.kind === "private"
                status: row.status
            }
            Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: row.status === "rejoining" ? qsTr("%1 (rejoining)").arg(row.name) : row.name
                opacity: row.status === "rejoining" || row.offline ? 0.5 : 1
                elide: Text.ElideRight
                font.bold: row.unread > 0 || row.kind === "console"
                font.pointSize: row.kind === "console" ? Qt.application.font.pointSize * 1.1 : Qt.application.font.pointSize
                color: row.highlighted ? palette.highlightedText : palette.text
            }
            Image {
                readonly property string icon: row.kind === "private" && row.awaiting && client.settings.show_awaiting !== false ? "reply"
                    : row.kind === "channel" && row.campaign ? "rectangle-ad" : ""
                visible: icon !== ""
                source: icon ? Desktop.ownIcon(icon, String(row.highlighted ? palette.highlightedText : palette.text)) : ""
                sourceSize: Qt.size(14, 14)
                opacity: 0.6
                Layout.preferredWidth: 14
                Layout.preferredHeight: 14
                HoverHandler { id: badgeHover }
                ToolTip.visible: badgeHover.hovered && icon !== ""
                ToolTip.text: icon === "reply" ? qsTr("Awaiting your reply") : qsTr("Posting ads here")
            }
        }
        // Pin and close show only while the row is hovered and are made then (a pair of styled
        // buttons per row added up). A handler's hover stays on over the buttons, the row's own
        // `hovered` doesn't, and asking the buttons made a binding loop.
        HoverHandler { id: rowHover }
        Loader {
            z: 2    // above the content item, so the name is covered
            active: row.kind !== "console" && rowHover.hovered
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            sourceComponent: Rectangle {
                id: patch
                width: buttons.width + 4
                height: row.height - 2
                color: row.highlighted ? palette.highlight : row.hoverColor
                Rectangle {
                    anchors.right: parent.left
                    width: 16
                    height: parent.height
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: Qt.alpha(patch.color, 0) }
                        GradientStop { position: 1; color: patch.color }
                    }
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    anchors.rightMargin: 2
                    anchors.verticalCenter: parent.verticalCenter
                    IconButton {
                        id: pin
                        objectName: "pin"
                        icon.name: "pin"
                        text: qsTr("Pin")
                        checkable: true
                        checked: row.pinned
                        onClicked: client.setPinned(row.key, !row.pinned)
                    }
                    IconButton {
                        id: closer
                        visible: !row.pinned
                        icon.name: "window-close"
                        text: row.kind === "channel" ? qsTr("Leave") : qsTr("Close")
                        onClicked: client.close(row.key)
                    }
                }
                Binding { target: pin; property: "icon.color"; value: palette.highlightedText; when: row.highlighted && !pin.checked }
                Binding { target: closer; property: "icon.color"; value: palette.highlightedText; when: row.highlighted }
            }
        }
    }

    Loader { active: Desktop.dev; source: "DevPage.qml" }

    Lazy { id: userMenuItem; host: page; component: userMenuComponent }
    Lazy { id: linkMenuItem; host: page; component: linkMenuComponent }
    Lazy { id: eiconMenuItem; host: page; component: eiconMenuComponent }
    Lazy { id: accountMenuItem; host: page; component: accountMenuComponent }
    readonly property bool userMenuOpen: userMenuItem.item?.opened ?? false
    Component {
        id: accountMenuComponent
        AppMenu {
            id: accountMenu
            function own(n, color) { return Desktop.ownIcon(n, String(color ?? palette.text)) }
            MenuItem { objectName: "viewProfile"; text: qsTr("View Profile"); icon.source: accountMenu.own("user"); icon.color: "transparent"; onTriggered: page.openProfile(client.character) }
            MenuItem { objectName: "setStatus"; text: qsTr("Set Status…"); icon.source: accountMenu.own("circle-user"); icon.color: "transparent"; onTriggered: statusDialog.openNow() }
            MenuSeparator {}
            MenuItem {
                objectName: "ads"
                text: qsTr("Ads…")
                icon.source: accountMenu.own("rectangle-ad", page.runningCampaigns > 0 ? Colors.positive : palette.text)
                icon.color: "transparent"
                onTriggered: page.showPostAds("")
            }
            AppMenuItem { objectName: "search"; text: qsTr("Search Characters…"); icon.name: "edit-find"; onTriggered: searchDialog.openNow() }
            AppMenuItem { objectName: "settings"; text: qsTr("Settings…"); icon.name: "configure"; onTriggered: page.settingsDialog.open() }
            MenuSeparator {}
            AppMenuItem { objectName: "logOut"; text: qsTr("Log Out"); icon.name: "system-log-out"; onTriggered: page.logoutRequested() }
        }
    }
    Component {
        id: userMenuComponent
        AppMenu {
            id: userMenu
            property var info: ({})
            property string key: ""
            function own(n) { return Desktop.ownIcon(n, String(palette.text)) }
            property int shared: 0
            function show(name, key) {
                info = client.user(name, key)
                userMenu.key = key
                shared = info.self ? 0 : JSON.parse(client.sharedChannels(name) || "[]").length
                client.prefetchName(name)
                openAtPointer()
            }
            onClosed: { preview.dismiss(true); page.hoveredLink = "" }

            RowLayout {
                spacing: 10
                Avatar { name: userMenu.info.name ?? ""; size: 64; visible: page.showAvatars; Layout.alignment: Qt.AlignTop; Layout.leftMargin: 8; Layout.topMargin: 4 }
                ColumnLayout {
                    spacing: 2
                    Layout.topMargin: 4
                    Layout.rightMargin: 8
                    Label {
                        textFormat: Text.PlainText
                        text: userMenu.info.name ?? ""
                        font.bold: true
                        font.pointSize: Colors.basePt * 1.1
                        color: Colors.gender(userMenu.info.gender)
                    }
                    RowLayout {
                        StatusIcon { status: userMenu.info.status ?? "" }
                        Label { text: Colors.statusLabel(userMenu.info.status); opacity: 0.8 }
                    }
                    BBText {
                        visible: source !== ""
                        source: userMenu.info.statusMessage ?? ""
                        renderer: client
                        host: page
                        conversation: userMenu.key
                        Layout.maximumWidth: 280
                        Layout.preferredWidth: Math.min(implicitWidth, 280)
                    }
                }
            }
            MenuSeparator {}
            MenuItem { text: qsTr("Send Message"); icon.source: userMenu.own("comment"); icon.color: "transparent"; enabled: !userMenu.info.self; onTriggered: client.openPrivate(userMenu.info.name) }
            MenuItem { text: qsTr("View Profile"); icon.source: userMenu.own("user"); icon.color: "transparent"; onTriggered: page.openProfile(userMenu.info.name) }
            AppMenuItem { text: qsTr("Open Profile in Browser"); icon.name: "globe"; onTriggered: Qt.openUrlExternally(client.profileUrl(userMenu.info.name)) }
            AppMenuItem {
                text: userMenu.info.bookmarked ? qsTr("Unbookmark") : qsTr("Bookmark")
                icon.name: userMenu.info.bookmarked ? "bookmark-remove" : "bookmark-new"
                enabled: !userMenu.info.self
                onTriggered: client.setBookmark(userMenu.info.name, !userMenu.info.bookmarked)
            }
            MenuItem { text: qsTr("Ad Log"); icon.source: userMenu.own("rectangle-ad"); icon.color: "transparent"; enabled: (userMenu.info.ads ?? 0) > 0; onTriggered: page.showAdLog(userMenu.info.name) }
            MenuItem {
                objectName: "sharedChannelsItem"
                text: qsTr("Shared Channels")
                icon.source: userMenu.own("hashtag")
                icon.color: "transparent"
                visible: !userMenu.info.self
                height: visible ? implicitHeight : 0
                enabled: userMenu.shared > 0
                onTriggered: page.showSharedChannels(userMenu.info.name)
            }
            MenuItem {
                text: userMenu.info.watched ? qsTr("Unwatch in This Channel") : qsTr("Watch in This Channel")
                icon.source: userMenu.own(userMenu.info.watched ? "eye-slash" : "eye")
                icon.color: "transparent"
                visible: userMenu.info.inChannel === true
                height: visible ? implicitHeight : 0
                onTriggered: client.toggleWatch(userMenu.info.name, userMenu.key)
            }
            MenuItem { text: userMenu.info.hidden ? qsTr("Show Ads") : qsTr("Hide Ads"); icon.source: userMenu.own("thumbs-down"); icon.color: "transparent"; onTriggered: client.toggleHidden(userMenu.info.name) }
            MenuItem {
                text: userMenu.info.ignored ? qsTr("Unignore") : qsTr("Ignore")
                icon.source: userMenu.own("circle-minus")
                icon.color: "transparent"
                enabled: !userMenu.info.self
                onTriggered: client.toggleIgnore(userMenu.info.name)
            }
            AppMenuItem { text: qsTr("Copy Name"); icon.name: "edit-copy"; onTriggered: page.copy(userMenu.info.name) }
            AppMenuItem { text: qsTr("Copy Profile Link"); icon.name: "edit-copy"; onTriggered: page.copy(client.profileUrl(userMenu.info.name)) }
            AppMenuItem { text: qsTr("Report…"); icon.name: "dialog-warning"; enabled: !userMenu.info.self; onTriggered: page.reportUser(userMenu.info.name, userMenu.key) }
        }
    }
    Component {
        id: linkMenuComponent
        AppMenu {
            id: linkMenu
            property string link: ""
            property var host: page
            property var from: null
            MenuItem { text: qsTr("Copy Link"); onTriggered: page.copy(linkMenu.link) }
            AppMenuItem {
                text: qsTr("Pin Preview")
                icon.name: "pin"
                visible: client.settings.link_preview !== false && client.canPreview(linkMenu.link)
                height: visible ? implicitHeight : 0
                onTriggered: linkMenu.host.linkPin(linkMenu.link, linkMenu.from)
            }
        }
    }
    Component { id: eiconMenuComponent; EiconMenu { client: page.client } }
}
