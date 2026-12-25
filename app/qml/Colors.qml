pragma Singleton
import QtQuick
import fcq

QtObject {
    property real customPt: 0
    readonly property real basePt: customPt > 0 ? customPt : Qt.application.font.pointSize > 0 ? Qt.application.font.pointSize : 10

    property color window: "white"
    property color base: "white"
    function picked(c) { return Desktop.readable(String(c), String(window), String(base)) }
    /// High-contrast theme: no shaded rows (Qt's Windows palette leaves AlternateBase at its own
    /// light gray under a black base).
    readonly property bool highContrast: Application.styleHints.accessibility.contrastPreference === Qt.HighContrast
    function scrollTo(f, y) { f.contentY = Math.max(f.originY, Math.min(f.originY + f.contentHeight - f.height, y)) }
    function copyKey(event) { return event.key === Qt.Key_C && event.modifiers === (Qt.ControlModifier | Qt.ShiftModifier) ? "text" : event.matches(StandardKey.Copy) ? "bbcode" : "" }
    function toggle(list, value) { return list.includes(value) ? list.filter(v => v !== value) : list.concat([value]) }
    function span(ms) {
        const s = Math.max(0, Math.round(ms / 1000)), m = Math.floor(s / 60)
        return m >= 60 ? qsTr("%1h %2m").arg(Math.floor(m / 60)).arg(m % 60) : qsTr("%1m %2s").arg(m).arg(s % 60)
    }
    function userOf(link) { return decodeURIComponent(link.slice(5).split("#")[0]) }
    function gender(g) { return picked(Desktop.genderColor(g ?? "", String(window))) }
    // State colours: the theme's where it has them, else Breeze's (Qt's palette has no roles for
    // these).
    function state(role, breeze) { void window; return Desktop.themeColor(role) || picked(breeze) }
    readonly property color positive: state("positive", "#27ae60")
    readonly property color neutral: state("neutral", "#f67400")
    readonly property color negative: state("negative", "#da4453")
    readonly property color gold: picked("#c9a227")
    function ad(p) { return p.window.hslLightness < 0.5 ? Qt.rgba(1, 1, 1, 0.1) : Qt.alpha(p.shadow, 0.22) }

    function status(s) {
        return s === "looking" ? positive : s === "dnd" ? negative : picked("#7f8c8d")
    }
    function statusOpacity(s) { return s === "offline" || !s ? 0.25 : ["away", "busy", "idle"].includes(s) ? 0.5 : 1 }

    readonly property var statuses: JSON.parse(Desktop.statuses())
    function statusIcon(s) {
        return Desktop.ownIcon(statuses.find(x => x.name === s)?.icon ?? "user-slash", String(status(s)))
    }

    function rankIcon(r) {
        return r ? Desktop.ownIcon(r, String(r === "gem" ? picked("#3daee9") : gold)) : ""
    }
    function rankLabel(r) {
        return ({ "gem": qsTr("Chat operator"), "key": qsTr("Channel owner"), "star": qsTr("Channel operator"), "shield-halved": qsTr("Room operator") })[r] ?? ""
    }

    function statusLabel(s) {
        const label = statuses.find(x => x.name === s)?.label
        return label ? qsTranslate("Settings", label) : (s ?? "")
    }

    property string clockFormat: "system"
    function clock(t) {
        const d = new Date(t * 1000)
        return clockFormat === "24" ? Qt.formatTime(d, "HH:mm") : clockFormat === "12" ? Qt.formatTime(d, "h:mm AP") : d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
    }
    function date(t) { return new Date(t * 1000).toLocaleDateString(Qt.locale(), Locale.ShortFormat) }

    function time(t, withDate) {
        return !withDate && new Date(t * 1000).toDateString() === new Date().toDateString() ? clock(t) : date(t) + " " + clock(t)
    }
}
