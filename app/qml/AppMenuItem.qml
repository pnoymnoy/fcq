import QtQuick
import QtQuick.Controls
import fcq

/// FCQ's own theme icons are one-colour and take the item's text colour (the style doesn't tint
/// menu icons). Not over a colour set here, file icons, or under KDE's or Windows' style. Decided
/// once at creation (see IconButton).
MenuItem {
    Component.onCompleted: if (Desktop.ownIcons && icon.color.a === 0 && icon.source.toString() === "" && Desktop.tintIcon(icon.name))
        icon.color = Qt.binding(() => down || highlighted ? palette.highlightedText : palette.text)
}
