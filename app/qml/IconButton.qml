import QtQuick
import QtQuick.Controls
import fcq

// Without the icon in the theme (and no `icon.source`), the text shows instead.
ToolButton {
    display: icon.source.toString() !== "" || Desktop.hasIcon(icon.name) ? AbstractButton.IconOnly : AbstractButton.TextOnly
    ToolTip.text: text
    ToolTip.visible: hovered && display === AbstractButton.IconOnly
    // FCQ's own icons are one-colour and take the text colour (the style doesn't tint tool button
    // icons). Not over a colour set here, file icons, or under KDE's or Windows' style. Decided
    // once at creation: a binding that read `icon` while setting its colour would loop.
    Component.onCompleted: if (Desktop.ownIcons && icon.color.a === 0 && icon.source.toString() === "" && Desktop.tintIcon(icon.name))
        icon.color = Qt.binding(() => palette.buttonText)
}
