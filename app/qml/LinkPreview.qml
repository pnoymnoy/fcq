import QtQuick
import QtQuick.Controls
import QtMultimedia
import fcq

// Link preview without a browser (Rising's design). Images by Qt's decoder, videos by Qt
// Multimedia, both via our local proxy; each falls back to the other. One for the app (ChatPage's):
// it moves to the overlay of the window whose link asked and goes (stopping media) when that window
// hides or another's link takes over.
Item {
    id: lp
    required property var client
    property bool active: true
    property int volume: 0

    property string url: ""
    property string media: ""
    property var found: null
    property string mode: ""
    property bool triedImage: false
    property bool triedVideo: false
    property string failures: ""
    property bool shown: false
    property bool pinned: false
    property bool dismissing: false
    property bool error: false
    property bool muted: volume <= 0
    property point anchor: Qt.point(-1, -1)
    property point pointer: Qt.point(-1, -1)
    property double shownAt: 0
    property double movedAt: 0
    property var waiting: null

    // Rising's widths (Bootstrap breakpoints): half the window on large screens, all of it on small.
    readonly property real fraction: !parent ? 1 : parent.width >= 1200 ? 0.5 : parent.width >= 992 ? 0.6 : parent.width >= 768 ? 0.7 : parent.width >= 576 ? 0.8 : 1
    x: 0
    y: 0
    z: 1000
    // Tooltips go in the overlay too: over the preview, not under.
    Component.onCompleted: ToolTip.toolTip.z = z + 1
    width: parent ? parent.width * fraction : 0
    height: parent ? (parent.height - y) * 0.7 : 0
    visible: shown

    // Another window's link takes over, unless a pinned preview is open (`force` for a pin of its
    // own).
    property var topOf: overlay => 0
    function place(overlay, force) {
        if (overlay && overlay !== parent) {
            if (pinned && !force) return false
            hide()
            parent = overlay
        }
        // Asked again on every show: a binding wouldn't see the layout move.
        if (parent) y = topOf(parent)
        return true
    }
    // Real pointer position, from a handler on the window's root item (hovered along with whatever
    // is under the pointer. An item filling the overlay took the hover from everything beneath).
    HoverHandler {
        parent: lp.parent?.Window.contentItem ?? lp
        onPointChanged: lp.pointerMoved(point.scenePosition)
    }
    Connections {
        target: lp.parent?.Window.window ?? null
        function onVisibleChanged() { if (!target.visible) lp.hide() }
    }

    function animState() { return [image.status, image.playing, image.paused, image.frameCount, image.currentFrame].join(" ") }
    readonly property alias frame: image.currentFrame

    function moved() { return Math.abs(pointer.x - anchor.x) > 1 || Math.abs(pointer.y - anchor.y) > 1 }

    function show(link, overlay) {
        const elsewhere = overlay && overlay !== parent
        if (!active || !client.canPreview(link) || !place(overlay)) return
        if (shown && !exitTimer.running && !moved()) return
        if (link === url && (shown || showTimer.running)) {
            exitTimer.stop()
            dismissing = false
            return
        }
        if (shown && pinned) return
        const instant = link === url && exitTimer.running
        // A link that came under a still pointer (the text moved) waits for the pointer to move on
        // it. A real move may reach the tracker just after.
        waiting = null
        if (!instant && !elsewhere && pointer.x >= 0 && Date.now() - movedAt > 100) { waiting = { link: link, overlay: overlay }; return }
        url = link
        exitTimer.stop()
        showTimer.interval = instant ? 0 : 225
        showTimer.restart()
    }
    function dismiss(force) {
        waiting = null
        if (pinned) return
        showTimer.stop()
        if (exitTimer.running || !shown) return
        dismissing = true
        if (!moved() && !force) return
        exitTimer.interval = Math.max(0, 100 - (Date.now() - shownAt))
        exitTimer.restart()
    }
    function pointerMoved(pos) {
        const still = pos.x === pointer.x && pos.y === pointer.y
        pointer = pos
        if (!still) movedAt = Date.now()
        if (!still && waiting) { const w = waiting; waiting = null; show(w.link, w.overlay) }
        if ((shown && !exitTimer.running && !dismissing) || showTimer.running) anchor = pos
        else if (shown && dismissing && moved() && !exitTimer.running) hide()
    }
    function togglePin(link, overlay) {
        if (!active || !client.canPreview(link)) return
        place(overlay, true)
        if (shown && link === url) {
            pinned = !pinned
            if (!pinned) return hide()
            exitTimer.stop()
            dismissing = false
            return
        }
        url = link
        open()
        pinned = true
    }
    property int resolveId: 0
    function open() {
        showTimer.stop()
        exitTimer.stop()
        shown = true
        dismissing = false
        shownAt = Date.now()
        anchor = pointer
        error = false
        reset()
        client.previewResolve(url, false, ++resolveId)
    }
    function reset() {
        mode = ""
        found = null
        triedImage = false
        triedVideo = false
        failures = ""
        image.source = ""
        player.stop()
        player.source = ""
        loadTimer.stop()
    }
    function showImage() {
        triedImage = true
        mode = "image"
        player.stop()
        if (!found.play) return failed("no local proxy")
        loadTimer.restart()
        image.source = found.play
    }
    function showVideo() {
        triedVideo = true
        mode = "video"
        image.source = ""
        if (!found.play) return failed("no local proxy for videos")
        loadTimer.restart()
        player.source = "cache:" + found.play
        player.play()
    }
    function failed(why) {
        failures += (failures ? " | " : "") + why
        if (mode === "image" && !triedVideo) return showVideo()
        if (mode === "video" && !triedImage) return showImage()
        loadTimer.stop()
        player.stop()
        // Retry a failed address once.
        if (found.cached) return reload()
        error = true
        if (Desktop.dev) client.previewPlaybackFailed(url, media, failures)
    }
    function hide() {
        showTimer.stop()
        exitTimer.stop()
        shown = false
        pinned = false
        dismissing = false
        url = ""
        muted = Qt.binding(() => volume <= 0)
        reset()
    }
    function reload() {
        error = false
        reset()
        client.previewResolve(url, true, ++resolveId)
    }

    Timer { id: showTimer; onTriggered: lp.open() }
    Timer { id: exitTimer; onTriggered: lp.hide() }
    // Neither decoder says anything about a server that never answers.
    Timer { id: loadTimer; interval: 20000; onTriggered: lp.failed("no data within 20 s") }
    Connections {
        target: lp.client
        function onPreviewResolved(link, json) {
            if (link !== lp.url || !lp.shown) return
            const m = JSON.parse(json)
            if (m.id !== lp.resolveId) return
            if (m.error) lp.error = true
            else {
                lp.media = m.url + " (via " + m.via + (m.referrer ? ", Referer " + m.referrer : "") + ")"
                lp.found = m
                if (m.image) lp.showImage(); else lp.showVideo()
            }
        }
    }

    readonly property real mediaW: mode === "image" ? image.implicitWidth : video.sourceRect.width
    readonly property real mediaH: mode === "image" ? image.implicitHeight : video.sourceRect.height
    readonly property real fit: mediaW > 0 && mediaH > 0 ? Math.min(width / mediaW, height / mediaH) : 0
    readonly property bool ready: fit > 0 && (mode === "image" ? image.status === Image.Ready
                                                               : player.playbackState === MediaPlayer.PlayingState)
    readonly property bool audioOnly: mode === "video" && player.hasAudio && !player.hasVideo
    onReadyChanged: if (ready) loadTimer.stop()
    onAudioOnlyChanged: if (audioOnly) loadTimer.stop()

    Rectangle {
        visible: lp.ready
        width: lp.mediaW * lp.fit
        height: lp.mediaH * lp.fit
        color: "black"
    }
    AnimatedImage {
        id: image
        visible: lp.mode === "image" && lp.ready
        width: lp.ready ? lp.mediaW * lp.fit : 1
        height: lp.ready ? lp.mediaH * lp.fit : 1
        asynchronous: true
        cache: false
        smooth: true
        mipmap: true
        // Loops forever, as videos do (Qt 6.12's default, whatever the GIF's own count).
        onStatusChanged: {
            // `playing` turns false after a still picture's one frame and stays false for every
            // later source of this AnimatedImage.
            if (status === Image.Ready) playing = true
            else if (status === Image.Error && lp.mode === "image" && lp.shown) lp.failed("Qt couldn't decode it as an image")
        }
    }
    MediaPlayer {
        id: player
        videoOutput: video
        loops: MediaPlayer.Infinite
        audioOutput: AudioOutput { volume: (lp.volume > 0 ? lp.volume : 50) / 100; muted: lp.muted }
        onErrorOccurred: (error, message) => { if (lp.mode === "video" && lp.shown) lp.failed("Qt Multimedia: " + message) }
    }
    VideoOutput {
        id: video
        visible: lp.mode === "video" && lp.ready
        width: lp.ready ? lp.mediaW * lp.fit : 1
        height: lp.ready ? lp.mediaH * lp.fit : 1
    }

    Rectangle {
        visible: !lp.ready
        width: statusLabel.implicitWidth + 24
        height: 40
        radius: 4
        color: Qt.rgba(0, 0, 0, 0.7)
        Label {
            id: statusLabel
            anchors.centerIn: parent
            color: "white"
            textFormat: Text.PlainText
            text: lp.error ? qsTr("No preview") : lp.audioOnly ? (lp.muted ? qsTr("♪ Audio (muted)") : qsTr("♪ Audio")) : qsTr("Loading preview…")
        }
    }

    Rectangle {
        visible: lp.ready && !!lp.found?.landed
        width: landedLabel.implicitWidth + 16
        height: landedLabel.implicitHeight + 6
        radius: 3
        color: Qt.rgba(0, 0, 0, 0.7)
        Label {
            id: landedLabel
            anchors.centerIn: parent
            color: "white"
            textFormat: Text.PlainText
            text: "→ " + (lp.found?.landed ?? "")
        }
    }

    component Tool: IconButton {
        focusPolicy: Qt.NoFocus
        implicitWidth: 32
        implicitHeight: 32
        icon.color: "white"
        palette.buttonText: "white"
        // A plate under the style's own background, not replacing it: the KDE style's button lost
        // its icon with `background` replaced.
        Rectangle { anchors.fill: parent; z: -2; radius: 3; color: Qt.rgba(0, 0, 0, 0.6) }
    }

    Row {
        id: toolbar
        visible: lp.pinned
        x: Math.max(0, (lp.ready ? lp.mediaW * lp.fit : statusLabel.implicitWidth + 24) - width)
        y: lp.ready ? 0 : 44
        spacing: 2
        Tool { icon.name: "view-refresh"; text: qsTr("Reload"); onClicked: lp.reload() }
        Tool { icon.name: "globe"; text: qsTr("Open in browser"); onClicked: Qt.openUrlExternally(lp.url) }
        Tool { visible: lp.mode === "video"; icon.name: lp.muted ? "audio-volume-muted" : "audio-volume-high"; text: lp.muted ? qsTr("Sound on") : qsTr("Sound off"); onClicked: lp.muted = !lp.muted }
        Tool { icon.name: "window-close"; text: qsTr("Close"); onClicked: lp.hide() }
    }
}
