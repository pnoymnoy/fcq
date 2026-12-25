import QtQuick
import QtQuick.Controls

Rectangle {
    id: msg
    required property double seq
    required property int kind
    required property string sender
    required property string html
    required property double time
    required property bool highlight
    required property string nameColor
    required property bool own
    property string rankName: ""
    required property string raw
    required property string overlays
    property var renderer: null
    property var host: null
    required property int index
    property var selection: null
    readonly property var selected: selection ? selection.rangeOf(index, selection.revision) : null
    function showSelection() {
        if (selected) body.select(selected[0], selected[1] < 0 ? body.length : selected[1])
        else if (body.selectionStart !== body.selectionEnd) body.deselect()
    }
    onSelectedChanged: showSelection()
    Component.onCompleted: { showSelection(); }
    property string conversation: ""
    property bool showPortrait: false
    property bool shaded: false
    property bool timeOnly: false
    property bool dimmed: false
    opacity: dimmed ? 0.55 : 1
    property double lastRead: -1
    property bool clipAds: false
    property bool expanded: false
    signal expandRequested()
    property alias textItem: body
    property real rightInset: 0

    readonly property bool portrait: showPortrait && kind < 5 && sender !== ""
    function compose(html) {
        const t = "<span style='color:" + dim + "'>[" + stamp + "]</span> "
        const badge = rankName ? "<img src='" + Colors.rankIcon(rankName) + "' width=12 height=12> " : ""
        const name = badge + "<a href='user:" + encodeURIComponent(sender) + "' style='text-decoration:none'>"
            + "<b><font color='" + (nameColor || palette.text) + "'>" + Qt.escapeHtml(sender) + "</font></b></a>"
        if (kind === 5) return t + "<span style='color:" + dim + "'>" + html + "</span>"   // event
        if (kind === 6) return t + html                                                            // broadcast
        // An action is italic, and [i] in it upright (3.0's `.message-action .bbcode em`).
        if (kind === 1) return "<style>i i{font-style:normal}</style>" + t + "<i>*" + name + html + "</i>"
        if (kind === 3) return t + name + " " + html                                              // roll
        return t + name + ": " + html
    }
    readonly property string dim: Qt.tint(palette.window, palette.placeholderText).toString()
    readonly property string stamp: timeOnly ? Colors.clock(time) : Colors.time(time, false)
    readonly property int prefixLength: stamp.length + 3 + (kind >= 5 ? 0 : kind === 1 ? 1 + sender.length : kind === 3 ? sender.length + 1 : sender.length + 2) + (rankName && kind < 5 ? 2 : 0)
    width: ListView.view ? ListView.view.width : implicitWidth
    // Clipped to about four lines with a fade at least an eicon tall (same cut over text or
    // images). Only if more is hidden.
    readonly property var foldLine: clipAds && kind === 2 && !expanded && body.width > 0 && body.contentHeight > 0
        ? body.positionToRectangle(body.positionAt(0, 4.5 * msg.host.fontSize)) : null
    readonly property real fadeHeight: foldLine ? Math.max(foldLine.height, 50) : 0
    readonly property bool clipped: foldLine !== null && foldLine.y > 0 && body.contentHeight > foldLine.y + fadeHeight
    height: (clipped ? foldLine.y + fadeHeight : Math.max(body.contentHeight, portrait ? 22 : 0)) + 6
    clip: clipped
    readonly property color rowColor: highlight ? Qt.alpha(Colors.positive, 0.15)
         : kind === 4 || kind === 6 ? Qt.alpha(Colors.negative, 0.2)
         : kind === 2 ? Colors.ad(palette)
         : (shaded || kind === 5) && !Colors.highContrast ? palette.alternateBase : "transparent"
    readonly property color ownTint: Qt.alpha(palette.highlight, 0.08)
    color: !own || highlight ? rowColor : rowColor.a === 0 ? ownTint : Qt.tint(rowColor, ownTint)

    Avatar {
        visible: msg.portrait
        x: 6; y: 3
        name: msg.sender
        size: 22
    }
    BBText {
        id: body
        x: msg.portrait ? 34 : 6
        y: 3
        width: parent.width - x - 6 - msg.rightInset
        html: msg.html
        overlays: msg.overlays ? msg.overlays.split("\n") : []
        source: msg.raw
        htmlFollowsColors: true
        renderer: msg.renderer
        compose: msg.compose
        prefixLength: msg.prefixLength
        host: msg.host
        conversation: msg.conversation
        messageIn: msg.conversation
        selection: msg.selection
    }
    // The fade reaches a little past the bottom (clipped off): at fractional scroll positions the
    // last pixel row would peek out. Made only for clipped ads.
    Loader {
        active: msg.clipped
        anchors.bottom: parent.bottom
        anchors.bottomMargin: -2
        width: parent.width
        height: msg.clipped ? msg.fadeHeight + 8 : 0
        sourceComponent: Rectangle {
            id: fade
            readonly property color under: Qt.tint(palette.window, msg.color)
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(fade.under.r, fade.under.g, fade.under.b, 0) }
                GradientStop { position: 0.7; color: Qt.rgba(fade.under.r, fade.under.g, fade.under.b, 0.55) }
                GradientStop { position: 1; color: Qt.tint(fade.under, Qt.rgba(0, 0, 0, 0.5)) }
            }
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 20
                color: expandHover.hovered ? Qt.alpha(palette.highlight, 0.3) : "transparent"
                Label { text: "▾"; anchors.centerIn: parent; color: palette.text; opacity: expandHover.hovered ? 1 : 0.7 }
                HoverHandler { id: expandHover; blocking: true; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: msg.expandRequested() }
            }
        }
    }
    // A hair over one device pixel, a hair above the bottom edge, where the next message's background
    // starts: always exactly the message's last row of pixels. Snapping it to a row ourselves broke
    // when the window's real scale rounds off 1.5 (every other line gone, lower down).
    Rectangle {
        // The window's ratio, not the screen's: on Wayland a 150% screen reports 2, its windows 1.5.
        readonly property real dpr: msg.Window.window?.devicePixelRatio ?? Screen.devicePixelRatio
        y: msg.height - 1.004 / dpr
        width: parent.width
        height: 1.002 / dpr
        color: palette.window.hslLightness < 0.2 ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(0, 0, 0, 0.12)
    }
    Rectangle {
        visible: msg.seq === msg.lastRead
        anchors.bottom: parent.bottom
        width: parent.width
        height: 2
        color: Colors.positive
    }
}
