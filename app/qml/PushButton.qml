import QtQuick.Controls

/// With its icon where the platform's push buttons have one (KDE), text only on Windows and macOS.
/// Not `text !== ""` in the binding: under FluentWinUI3 that crashed dialogs as they were made.
Button {
    display: Qt.platform.os === "windows" || Qt.platform.os === "osx" ? AbstractButton.TextOnly : AbstractButton.TextBesideIcon
}
