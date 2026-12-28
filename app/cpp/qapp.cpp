#include <QtCore/QCryptographicHash>
#include <QtCore/QDateTime>
#include <QtCore/QLocale>
#include <QtCore/QDebug>
#include <QtCore/QElapsedTimer>
#include <QtCore/QLoggingCategory>
#include <QtGui/QClipboard>
#include <QtGui/QIcon>
#include <QtGui/QFont>
#include <QtGui/QFontMetricsF>
#include <QtGui/QPainterPath>
#include <QtGui/QRawFont>
#include <QtCore/QOperatingSystemVersion>
#include <QtGui/QPalette>
#include <QtGui/QStyleHints>
#include <QtCore/QSettings>
#include <QtCore/QStandardPaths>
#include <QtCore/QDir>
#include <QtCore/QSet>
#include <QtGui/QKeyEvent>
#include <QtCore/QStorageInfo>
#include <QtNetwork/QHostAddress>
#include <QtNetwork/QLocalServer>
#include <QtNetwork/QLocalSocket>
#include <QtNetwork/QNetworkProxy>
#include <QtQml/qqmldebug.h>
#include <QtWidgets/QProxyStyle>
#include <fcq/eicon.h>
#include <fcq/inputformat.h>
#include <fcq/spell.h>
#include <fcq/qapp.h>
#include <fcq/idle.h>
#include <fcq/tray.h>

#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>

#include <QtCore/QFile>
#include <QtCore/QFileInfo>
#include <QtCore/QLibrary>
#include <QtCore/QLibraryInfo>
#include <QtQuickControls2/QQuickStyle>
#include <QtCore/QTimer>
#include <QtCore/QTranslator>
#include <QtCore/QRegularExpression>

#ifdef Q_OS_WIN
#include <QtCore/qt_windows.h>
#endif
#include <algorithm>
#include <utility>
#include <string>
#include <vector>

// Built for Qt 6.12: Settings' tooltips, the spell-check squiggle and emoji Backspace rely on it.
static_assert(QT_VERSION >= QT_VERSION_CHECK(6, 12, 0), "FCQ needs Qt 6.12 or later");

static int s_argc;
static std::vector<std::string> s_args;
static std::vector<char*> s_argv;

#ifdef __linux__
// FFmpeg prints a stream dump per file and errors for every cut-short preview download. Real
// failures reach the preview log via Qt's errors, so only fatal ones here. Same libavutil as Qt's
// plugin, so the level is shared.
extern "C" void av_log_set_level(int level);
constexpr int AV_LOG_FATAL = 8;
extern "C" void av_max_alloc(size_t max);
#endif
// A 10-bit 4K picture's memory usage
constexpr size_t kMaxFrameBytes = 4096 * 2304 * 3;

static QtMessageHandler s_defaultHandler = nullptr;

// Harmless noise, dropped: Qt's closed-socket warning on aborted preview downloads, unreadable
// images (a video preview), each pass of a looping HTTP video; the font database noting a script
// needing OpenType.
static void filterMessages(QtMsgType type, const QMessageLogContext& context, const QString& message)
{
    if (message.startsWith(u"QIODevice::read (QSslSocket): device not open") || message.contains(u"Error Reading Animated Image File")
        || message.startsWith(u"QFFmpeg::Demuxer received AVPacket with pts == AV_NOPTS_VALUE")
        || message.startsWith(u"OpenType support missing for"))
        return;
    s_defaultHandler(type, context, message);
}

// List rows (channels, PMs, names) get a pointing hand like links, set when first hovered. ComboBox
// popups and Menu items keep the arrow: only their list's owner (a popup whose parent is the
// ComboBox/Menu) tells them from list rows.
static void handCursor(QObject* object)
{
    if (!object->inherits("QQuickItemDelegate"))
        return;
    auto item = static_cast<QQuickItem*>(object);
    for (auto a = item->parentItem(); a; a = a->parentItem())
        for (QObject* o = a; o; o = o->parent())
            if (o->inherits("QQuickComboBox") || o->inherits("QQuickMenu"))
                return;
    if (item->cursor().shape() != Qt::PointingHandCursor)
        item->setCursor(Qt::PointingHandCursor);
}

// Windows-as-dialogs (Popup.Window) give their graphics back once hidden a minute: Qt keeps each
// window's render thread, context and scene graph after it closes. Not at once: reopening soon
// would wait for a new context.
static void releaseHidden(QObject* object, bool hidden)
{
    auto window = object->isWindowType() ? qobject_cast<QQuickWindow*>(object) : nullptr;
    if (!window || !window->transientParent())
        return;
    window->setPersistentGraphics(true);
    window->setPersistentSceneGraph(true);
    if (hidden) {
        QTimer::singleShot(60000, window, [window] {
            if (window->isVisible())
                return;
            window->setPersistentGraphics(false);
            window->setPersistentSceneGraph(false);
            window->releaseResources();
        });
    }
}

// A palette FCQ set (a 3.0 scheme, Windows' inactive text) reaches a new Qt Quick window's controls
// only with a palette change: under Fusion they got the desktop's colours on the scheme's
// background.
static void inheritAppPalette(QObject* object)
{
    if (!QCoreApplication::testAttribute(Qt::AA_SetPalette) || !object->isWindowType() || !qobject_cast<QQuickWindow*>(object))
        return;
    QEvent changed(QEvent::ApplicationPaletteChange);
    QCoreApplication::sendEvent(object, &changed);
}

// Mnemonic underlines only while Alt is held, as KDE and Windows. Fusion underlines always.
static bool s_altDown = false;
class AltUnderlines : public QProxyStyle {
public:
    using QProxyStyle::QProxyStyle;
    int styleHint(StyleHint hint, const QStyleOption* option = nullptr, const QWidget* widget = nullptr, QStyleHintReturn* data = nullptr) const override
    {
        return hint == SH_UnderlineShortcut ? s_altDown : QProxyStyle::styleHint(hint, option, widget, data);
    }
};

// Wheel time: tells the user's scrolling from content-driven movement (ConversationView keeps
// following through that).
static QElapsedTimer s_sinceWheel;

std::int64_t fcq_ms_since_wheel()
{
    return s_sinceWheel.isValid() ? s_sinceWheel.elapsed() : INT64_MAX;
}

// KDE's style colours controls from a KDE colour file, never the palette, so outside KDE's platform
// theme System writes the palette as one (a new name per change: KColorScheme rereads only those).
static bool s_systemColors = false, s_paletteFile = false, s_kdeTheme = false;
static bool s_ownIcons = false, s_ownTheme = false;
static QSet<QString> s_filledIcons;

static QString s_cacheDir;

static QString schemeDir()
{
    return s_cacheDir + u"/colors";
}

static void followPlatformPalette()
{
    if (!s_paletteFile || !s_systemColors)
        return;
    const QPalette p = QGuiApplication::palette();
    QByteArray colors;
    auto set = [&](const char* name, QPalette::ColorRole bg, QPalette::ColorRole alternate, QPalette::ColorRole fg) {
        const auto rgb = [](const QColor& c) { return QByteArray::number(c.red()) + ',' + QByteArray::number(c.green()) + ',' + QByteArray::number(c.blue()); };
        colors += "[Colors:" + QByteArray(name) + "]\nBackgroundNormal=" + rgb(p.color(bg)) + "\nBackgroundAlternate=" + rgb(p.color(alternate))
            + "\nForegroundNormal=" + rgb(p.color(fg)) + "\nForegroundInactive=" + rgb(p.color(QPalette::Disabled, fg))
            + "\nForegroundLink=" + rgb(p.color(QPalette::Link)) + "\nForegroundVisited=" + rgb(p.color(QPalette::LinkVisited))
            + "\nDecorationFocus=" + rgb(p.color(QPalette::Highlight)) + "\nDecorationHover=" + rgb(p.color(QPalette::Highlight)) + "\n\n";
    };
    set("Window", QPalette::Window, QPalette::Window, QPalette::WindowText);
    set("View", QPalette::Base, QPalette::AlternateBase, QPalette::Text);
    set("Button", QPalette::Button, QPalette::Button, QPalette::ButtonText);
    set("Selection", QPalette::Highlight, QPalette::Highlight, QPalette::HighlightedText);
    set("Tooltip", QPalette::ToolTipBase, QPalette::ToolTipBase, QPalette::ToolTipText);
    const QString path = schemeDir() + u"/system-" + QString::fromLatin1(QCryptographicHash::hash(colors, QCryptographicHash::Sha1).toHex().left(12)) + u".colors";
    const QString old = qApp->property("KDE_COLOR_SCHEME_PATH").toString();
    if (old == path)
        return;
    QDir().mkpath(schemeDir());
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(colors) != colors.size())
        return;
    file.close();
    if (QFileInfo(old).fileName().startsWith(u"system-"))
        QFile::remove(old);
    qApp->setProperty("KDE_COLOR_SCHEME_PATH", path);
    // The style may have synced already, from the old file.
    QEvent changed(QEvent::ApplicationPaletteChange);
    QCoreApplication::sendEvent(qApp, &changed);
}

#ifdef Q_OS_WIN
// Windows keeps a window's text as is while another window is active; Qt's high-contrast palette
// gives inactive text the disabled colour (green in High Contrast Black). Set again at each palette
// change.
static void keepInactiveText()
{
    if (!s_systemColors)
        return;
    QPalette p = QGuiApplication::palette();
    const QColor active = p.color(QPalette::Active, QPalette::WindowText);
    if (p.color(QPalette::Inactive, QPalette::WindowText) == active)
        return;
    p.setColor(QPalette::Inactive, QPalette::WindowText, active);
    QApplication::setPalette(p);
}
#endif

// One filter for all of the above: each filter is a call per event.
class AppEvents : public QObject {
public:
    using QObject::QObject;
    bool eventFilter(QObject* object, QEvent* event) override
    {
        switch (event->type()) {
        case QEvent::HoverEnter:
            handCursor(object);
            break;
        case QEvent::Show:
            inheritAppPalette(object);
            releaseHidden(object, false);
            break;
        case QEvent::Hide:
            releaseHidden(object, true);
            break;
        case QEvent::KeyPress:
        case QEvent::KeyRelease:
            if (static_cast<QKeyEvent*>(event)->key() == Qt::Key_Alt)
                s_altDown = event->type() == QEvent::KeyPress;
            break;
        case QEvent::ApplicationDeactivate:
            s_altDown = false;
            break;
        case QEvent::Wheel:
            s_sinceWheel.start();
            break;
        case QEvent::ApplicationPaletteChange:
            if (object == qApp) {
                followPlatformPalette();
#ifdef Q_OS_WIN
                keepInactiveText();
#endif
            }
            break;
        default:
            break;
        }
        return false;
    }
};

#ifdef Q_OS_WIN
// Windows has no icon theme and Qt's icon font covers only freedesktop names: KDE's names we use are
// drawn from the installed font (not ours to ship) into a folder Qt searches after the theme.
static void addGlyphIcons()
{
    static const std::pair<const char*, char16_t> glyphs[] = {
        {"configure", 0xE713}, {"globe", 0xE774}, {"pin", 0xE718},
        {"bookmark-new", 0xE734}, {"bookmark-remove", 0xE8D9}, {"view-hidden", 0xED1A},
        {"document-import", 0xE8B5}, {"document-export", 0xEDE1}, {"view-history", 0xE81C}, {"list-add-user", 0xE8FA},
        {"help-contextual", 0xE946}, {"format-text-code", 0xECE4}, {"tools-wizard", 0xE90F}, {"network-connect", 0xE703},
        {"system-switch-user", 0xE748}, {"insert-text", 0xF0E3}, {"document-edit", 0xE70F}, {"document-preview", 0xE890},
        {"format-fill-color", 0xE790}, {"group", 0xE716}, {"view-list-details", 0xEA37}, {"document-open-folder", 0xE838},
        {"dialog-ok", 0xE73E}, {"dialog-ok-apply", 0xE73E}, {"dialog-cancel", 0xE711}, {"dialog-close", 0xE711},
        {"window-minimize", 0xE921}, {"go-jump", 0xE8AD},
    };
    QFont font(QOperatingSystemVersion::current() >= QOperatingSystemVersion::Windows11 ? QStringLiteral("Segoe Fluent Icons") : QStringLiteral("Segoe MDL2 Assets"));
    constexpr int size = 64;
    font.setPixelSize(size);
    const QRawFont raw = QRawFont::fromFont(font);
    const QFontMetricsF metrics(font);
    const QString dir = QDir::tempPath() + u"/fcq-icons";
    QDir().mkpath(dir);
    const auto n = [](qreal v) { return QString::number(v, 'f', 2); };
    for (auto [name, glyph] : glyphs) {
        const QString icon = QString::fromLatin1(name);
        // Windows 10's font has no struck-out eye (11's Hide): its eye, struck out here.
        const bool strike = icon == u"view-hidden" && !raw.supportsCharacter(QChar{glyph});
        if (strike)
            glyph = 0xE890;
        const QString text(QChar{glyph});
        if (QIcon::hasThemeIcon(icon) || !raw.supportsCharacter(QChar{glyph}))
            continue;
        // Centred in the square as Qt centres its own (the line, not the ink).
        QPainterPath path;
        path.addText((size - metrics.horizontalAdvance(text)) / 2, (size - metrics.height()) / 2 + metrics.ascent(), font, text);
        if (strike) {
            const QRectF box = path.boundingRect();
            const qreal half = std::max(box.width(), box.height()) / 2;
            QPainterPath diagonal(box.center() - QPointF(half, half));
            diagonal.lineTo(box.center() + QPointF(half, half));
            QPainterPathStroker stroker;
            stroker.setWidth(size / 16.0);
            const QPainterPath bar = stroker.createStroke(diagonal);
            stroker.setWidth(size / 16.0 * 3);
            path = path.subtracted(stroker.createStroke(diagonal)).united(bar);
        }
        QString d;
        for (int i = 0; i < path.elementCount(); ++i) {
            const auto e = path.elementAt(i);
            d += (e.type == QPainterPath::MoveToElement ? u"M" : e.type == QPainterPath::LineToElement ? u"L" : e.type == QPainterPath::CurveToElement ? u"C" : u" ") + n(e.x) + u' ' + n(e.y);
        }
        QFile file(dir + u'/' + icon + u".svg");
        if (file.open(QIODevice::WriteOnly))
            file.write(QStringLiteral("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 %1 %1\"><path fill-rule=\"%2\" d=\"%3\"/></svg>")
                           .arg(size).arg(path.fillRule() == Qt::WindingFill ? u"nonzero" : u"evenodd").arg(d).toUtf8());
    }
    QIcon::setFallbackSearchPaths(QIcon::fallbackSearchPaths() << dir);
}
#endif

static QByteArray s_launchToken;

std::unique_ptr<QApplication> fcq_new_application(const rust::Vec<rust::String>& args, rust::Str id, rust::Str appId, rust::Str displayName, rust::Str version)
{
#ifdef __linux__
    av_log_set_level(AV_LOG_FATAL);
    av_max_alloc(kMaxFrameBytes);
#elif defined(_WIN32)
    if (const auto limit = reinterpret_cast<void (*)(size_t)>(QLibrary::resolve(QStringLiteral("avutil-61"), "av_max_alloc")))
        limit(kMaxFrameBytes);
#endif
    // Our proxy (http) and qrc sounds, which Qt copies to a temp file (file): FFmpeg may open
    // nothing else (data:, concat:, pipe:...). Rust's set_var doesn't reach Qt on Windows.
    if (!qEnvironmentVariableIsSet("QT_FFMPEG_PROTOCOL_WHITELIST"))
        qputenv("QT_FFMPEG_PROTOCOL_WHITELIST", "cache,file,http,tcp");
    s_defaultHandler = qInstallMessageHandler(filterMessages);
    // Qt may take it from the environment once a window shows.
    s_launchToken = qgetenv("XDG_ACTIVATION_TOKEN");
    for (const auto& a : args)
        s_args.emplace_back(a);
    const QString theme = qEnvironmentVariable("QT_QPA_PLATFORMTHEME");
    const QStringList desktops = qEnvironmentVariable("XDG_CURRENT_DESKTOP").split(u':');
#if !defined(Q_OS_WIN) && !defined(Q_OS_DARWIN)
    // GNOME: Qt's GNOME theme (Fusion's palette, light or dark with GNOME's style), not the GTK
    // theme Qt picks first: that takes GTK 3's colours, and GNOME's style doesn't reach GTK 3
    // (Adwaita stays light). An argument; a given -platformtheme or QT_QPA_PLATFORMTHEME wins.
    const bool gnomeTheme = std::find(s_args.begin(), s_args.end(), "-platformtheme") == s_args.end()
        && (theme == u"gnome" || (theme.isEmpty() && desktops.contains(u"GNOME")));
    if (gnomeTheme && theme.isEmpty())
        s_args.insert(s_args.end(), { "-platformtheme", "gnome" });
#endif
#ifdef Q_OS_WIN
    // Tray menu drawn by Qt in the widgets' style (dark in dark mode), not the native Win32 menu Qt
    // makes for Quick Controls apps, which stays light. An argument, not QT_QPA_PLATFORM, which
    // programs FCQ starts would inherit; a given one wins.
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM") && std::find(s_args.begin(), s_args.end(), "-platform") == s_args.end())
        s_args.insert(s_args.end(), { "-platform", "windows:menus=none" });
#endif
    for (auto& a : s_args)
        s_argv.push_back(a.data());
    s_argv.push_back(nullptr);
    s_argc = static_cast<int>(s_args.size());
    // Noise nobody can act on: image decoders on others' uploads, Qt Multimedia's FFmpeg banner,
    // "could not open media" and "demuxing failed" for cut-short or looping previews, Qt
    // Wayland's "Trying to disable ... but 0x0 is focused". Lowest priority: QT_LOGGING_RULES still
    // overrides.
    QLoggingCategory::setFilterRules(QStringLiteral(
        "qt.gui.imageio.info=false\nqt.gui.imageio.warning=false\nqt.multimedia.ffmpeg.info=false\n"
        "qt.multimedia.ffmpeg.mediadataholder.warning=false\nqt.multimedia.ffmpeg.demuxer.warning=false\n"
        "qt.qpa.wayland.textinput.warning=false"));
#ifdef FCQ_DEV
    // Lets qmlprofiler connect.
    if (qEnvironmentVariableIsSet("FCQ_QML_PROFILE"))
        QQmlDebuggingEnabler::enableDebugging(false);
#endif
    // Qt registers with the desktop portal as the application is created, under the desktop file
    // name. Set later, the registration waits for the event loop and other portal calls take the
    // connection ("already associated").
    QApplication::setApplicationName(QString::fromUtf8(id.data(), id.size()));
    QApplication::setDesktopFileName(QString::fromUtf8(appId.data(), appId.size()));
    QApplication::setApplicationDisplayName(QString::fromUtf8(displayName.data(), displayName.size()));
    QApplication::setApplicationVersion(QString::fromUtf8(version.data(), version.size()));
    const bool kdeTheme = theme == u"kde" || ((theme.isEmpty() || theme == u"xdgdesktopportal") && desktops.contains(u"KDE"));
    // Qt's own KDE theme (the AppImage in Plasma) rereads kdeglobals only when the portal says
    // KDE's colour scheme changed, which a global theme switch doesn't: it only changes the
    // portal's light/dark setting, which Qt gives its GNOME theme alone. Qt's map of those signals,
    // read as the theme starts, gives it to the KDE theme too; taken back after, for programs FCQ
    // starts.
    const bool signalMap = kdeTheme && qEnvironmentVariableIsEmpty("QT_QPA_DBUS_SIGNALS");
    if (signalMap)
        qputenv("QT_QPA_DBUS_SIGNALS", ":/qt/qml/fcq/qt-dbus-signals.json");
    auto app = std::make_unique<QApplication>(s_argc, s_argv.data());
    if (signalMap)
        qunsetenv("QT_QPA_DBUS_SIGNALS");
#if !defined(Q_OS_WIN) && !defined(Q_OS_DARWIN)
    // Qt's GNOME theme keeps its first palette until an app asks for a scheme, so each change asks
    // and withdraws. Not under Qt's GTK theme: there a request re-emits the change, endlessly.
    if (gnomeTheme) {
        QObject::connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, app.get(), [] {
            QGuiApplication::styleHints()->setColorScheme(Qt::ColorScheme::Light);
            QGuiApplication::styleHints()->unsetColorScheme();
        });
    }
#endif
    QIcon icon;
    for (int size : { 16, 22, 32, 48, 64, 256 })
        icon.addFile(QStringLiteral(":/qt/qml/fcq/icons/fcq-%1.png").arg(size));
    app->setWindowIcon(icon);
    // Our texts in the first system language we have a translation for, else English (its file has
    // the plural forms). Qt's own strings in that language too, or the UI ends up half translated.
    auto* own = new QTranslator(app.get());
    if (!own->load(QLocale(), QApplication::applicationName(), QStringLiteral("_"), QStringLiteral(":/i18n")))
        (void)own->load(QApplication::applicationName() + QStringLiteral("_en"), QStringLiteral(":/i18n"));
    app->installTranslator(own);
    auto* qt = new QTranslator(app.get());
    if (qt->load(QStringLiteral("qt_") + own->language(), QLibraryInfo::path(QLibraryInfo::TranslationsPath)))
        app->installTranslator(qt);
    // KDE's desktop style when installed and the user hasn't picked one, as KDE's apps do. Through
    // QQuickStyle, not the environment, which programs FCQ starts would inherit. Windows:
    // FluentWinUI3 (Qt's default "Windows" has no dark variant: a dark desktop got light controls).
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
#ifdef Q_OS_WIN
        QQuickStyle::setStyle(QStringLiteral("FluentWinUI3"));
#else
        if (QFileInfo::exists(QLibraryInfo::path(QLibraryInfo::QmlImportsPath) + u"/org/kde/desktop"))
            QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
#endif
    }
#ifdef Q_OS_WIN
    addGlyphIcons();
#elif !defined(Q_OS_DARWIN)
    // FCQ's own icon theme (Breeze's drawings, packaging/breeze-icons.sh) wherever KDE's style
    // isn't drawing. One-colour, takes the text colour (Desktop.tintIcon) so it follows light, dark
    // and FCQ's colours live, which Qt doesn't do for a theme's icons.
    if (QQuickStyle::name() != u"org.kde.desktop") {
        QIcon::setThemeSearchPaths(QIcon::themeSearchPaths() << QStringLiteral(":/qt/qml/fcq/icons"));
        const QString system = QIcon::themeName();
        // Not for GNOME's theme (Adwaita keeps icons under "-symbolic" names since 45, so KDE's
        // names landed in AdwaitaLegacy's old ones) nor for Breeze (same drawings). Any other theme
        // was someone's choice (qt6ct, desktop settings): it stays and FCQ's fills only the names
        // it lacks.
        static const QStringList replaced{QString(), QStringLiteral("hicolor"), QStringLiteral("Adwaita"), QStringLiteral("breeze"), QStringLiteral("breeze-dark")};
        if (replaced.contains(system, Qt::CaseInsensitive)) {
            QIcon::setThemeName(QStringLiteral("fcq"));
            QIcon::setFallbackThemeName(system);
            s_ownTheme = true;
        } else {
            for (const QString& file : QDir(QStringLiteral(":/qt/qml/fcq/icons/fcq/22")).entryList(QDir::Files)) {
                const QString name = file.chopped(4);   // ".svg"
                if (!QIcon::hasThemeIcon(name))
                    s_filledIcons.insert(name);
            }
            QIcon::setFallbackThemeName(QStringLiteral("fcq"));
        }
        s_ownIcons = true;
    }
#endif
    s_kdeTheme = kdeTheme;
    s_paletteFile = QQuickStyle::name() == u"org.kde.desktop" && !kdeTheme;
    // The widgets' style: the tray menu's on Windows, and it polishes the palette. Windows 10's
    // WindowsVista can't draw dark and turns the palette light in dark mode, under FluentWinUI3's
    // dark controls; Windows 11's handles dark and runs on 10 since Qt 6.8.1.
    const QString widgetStyle = app->style()->name();
    app->setStyle(new AltUnderlines(widgetStyle.compare(u"windowsvista", Qt::CaseInsensitive) == 0 ? QStringLiteral("windows11") : widgetStyle));
    app->installEventFilter(new AppEvents(app.get()));
    fcq_register_eicon_image();
    fcq_register_input_format();
    fcq_register_spell();
    fcq_register_tray();
    fcq_register_idle();
    return app;
}

// 3.0's colour schemes (app/colors/*.colors, KDE format). KDE's style and Kirigami read the scheme
// from a KDE colour file: KDE_COLOR_SCHEME_PATH names another (as KColorSchemeManager does), then
// the palette changes and they sync. Qt's own styles take the palette alone.
static QPalette schemePalette(const QString& path)
{
    QSettings f(path, QSettings::IniFormat);
    auto color = [&](const char* group, const char* key) {
        const QVariant v = f.value(QString::fromLatin1("Colors:%1/%2").arg(group, key));
        const QStringList c = v.metaType().id() == QMetaType::QStringList ? v.toStringList() : v.toString().split(u',');
        return c.size() >= 3 ? QColor(c[0].toInt(), c[1].toInt(), c[2].toInt()) : QColor();
    };
    QPalette p;
    const QColor button = color("Button", "BackgroundNormal"), muted = color("View", "ForegroundInactive");
    p.setColor(QPalette::Window, color("Window", "BackgroundNormal"));
    p.setColor(QPalette::WindowText, color("Window", "ForegroundNormal"));
    p.setColor(QPalette::Base, color("View", "BackgroundNormal"));
    p.setColor(QPalette::AlternateBase, color("View", "BackgroundAlternate"));
    p.setColor(QPalette::Text, color("View", "ForegroundNormal"));
    p.setColor(QPalette::Button, button);
    p.setColor(QPalette::ButtonText, color("Button", "ForegroundNormal"));
    p.setColor(QPalette::Highlight, color("Selection", "BackgroundNormal"));
    p.setColor(QPalette::Accent, color("Selection", "BackgroundNormal"));
    p.setColor(QPalette::HighlightedText, color("Selection", "ForegroundNormal"));
    p.setColor(QPalette::ToolTipBase, color("Tooltip", "BackgroundNormal"));
    p.setColor(QPalette::ToolTipText, color("Tooltip", "ForegroundNormal"));
    p.setColor(QPalette::Link, color("View", "ForegroundLink"));
    p.setColor(QPalette::LinkVisited, color("View", "ForegroundVisited"));
    p.setColor(QPalette::PlaceholderText, muted);
    p.setColor(QPalette::BrightText, Qt::white);
    p.setColor(QPalette::Light, button.lighter(150));
    p.setColor(QPalette::Midlight, button.lighter(125));
    p.setColor(QPalette::Mid, button.darker(130));
    p.setColor(QPalette::Dark, button.darker(200));
    p.setColor(QPalette::Shadow, Qt::black);
    for (auto role : { QPalette::WindowText, QPalette::Text, QPalette::ButtonText })
        p.setColor(QPalette::Disabled, role, muted);
    return p;
}

namespace {
class AppProxy : public QNetworkProxyFactory {
public:
    AppProxy(QString mode, QNetworkProxy manual) : m_mode(std::move(mode)), m_manual(std::move(manual)) {}
    QList<QNetworkProxy> queryProxy(const QNetworkProxyQuery& query) override
    {
        const QString host = query.peerHostName();
        if (m_mode == u"none" || host == u"localhost" || QHostAddress(host).isLoopback())
            return { QNetworkProxy::NoProxy };
        if (m_mode == u"manual")
            return { m_manual };
        // What Qt reads on Linux without libproxy: only lower-case http_proxy, https_proxy,
        // ftp_proxy, all_proxy, no_proxy (the net module copies upper-case ones), http://,
        // socks5://, socks5h:// URLs, no_proxy as host names and domain suffixes. With libproxy:
        // its settings.
        return QNetworkProxyFactory::systemProxyForQuery(query);
    }

private:
    QString m_mode;
    QNetworkProxy m_manual;
};
}

void fcq_set_proxy(rust::Str mode, rust::Str host, std::uint16_t port, rust::Str user, rust::Str password)
{
    const auto str = [](rust::Str s) { return QString::fromUtf8(s.data(), static_cast<qsizetype>(s.size())); };
    QNetworkProxy manual(QNetworkProxy::Socks5Proxy, str(host), port, str(user), str(password));
    // Without the lookup capability Qt resolves host names itself and sends the address.
    manual.setCapabilities(manual.capabilities() & ~QNetworkProxy::HostNameLookupCapability);
    QNetworkProxyFactory::setApplicationProxyFactory(new AppProxy(str(mode), manual));
}

void fcq_apply_look(rust::Str colors, double pointSize, rust::Str cache)
{
    s_cacheDir = QString::fromUtf8(cache.data(), static_cast<qsizetype>(cache.size()));
    static const QFont systemFont = QApplication::font();
    static bool fontSet = false;
    if (!std::exchange(fontSet, true)) {
        QFont f = systemFont;
        if (pointSize > 0)
            f.setPointSizeF(pointSize);
        QApplication::setFont(f);
    }
    const QString name = QString::fromUtf8(colors.data(), static_cast<qsizetype>(colors.size()));
    s_systemColors = name == u"system";
    if (s_systemColors) {
        if (!s_paletteFile)
            qApp->setProperty("KDE_COLOR_SCHEME_PATH", QVariant());
#ifdef Q_OS_WIN
        QGuiApplication::styleHints()->setColorScheme(Qt::ColorScheme::Unknown);
#endif
        // An empty palette gives it back to the platform theme, which then keeps it current.
        QApplication::setPalette(QPalette());
        followPlatformPalette();
#ifdef Q_OS_WIN
        keepInactiveText();
#endif
    } else {
        // The property needs a file path: the scheme goes to the cache folder.
        static const QRegularExpression plain(QStringLiteral("^[a-z0-9_-]+$"));
        if (!plain.match(name).hasMatch() || !QFile::exists(QStringLiteral(":/qt/qml/fcq/colors/") + name + QStringLiteral(".colors")))
            return;
        const QString dir = schemeDir();
        const QString path = dir + u'/' + name + u".colors";
        QDir().mkpath(dir);
        QFile::remove(path);
        QFile::copy(QStringLiteral(":/qt/qml/fcq/colors/") + name + QStringLiteral(".colors"), path);
        QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
        qApp->setProperty("KDE_COLOR_SCHEME_PATH", path);
        const QPalette palette = schemePalette(path);
#ifdef Q_OS_WIN
        // FluentWinUI3 draws controls (and Windows the title bar) light or dark by the
        // application's scheme, not the palette.
        QGuiApplication::styleHints()->setColorScheme(palette.color(QPalette::Window).lightness() < 128 ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);
#endif
        QApplication::setPalette(palette);
    }
}

// Only a KDE colour scheme has these (Qt's palette has no roles for them): under KDE's platform
// theme the scheme's View colours from kdeglobals (user's file before the system's), else Breeze's.
// Elsewhere Colors.qml picks them, contrast-checked.
rust::String fcq_theme_color(rust::Str role)
{
    if (!s_systemColors || !s_kdeTheme)
        return {};
    const QString r = QString::fromUtf8(role.data(), static_cast<qsizetype>(role.size()));
    const QString key = u"Colors:View/Foreground" + r.left(1).toUpper() + r.mid(1);
    for (const QString& path : QStandardPaths::locateAll(QStandardPaths::GenericConfigLocation, QStringLiteral("kdeglobals"))) {
        const QVariant v = QSettings(path, QSettings::IniFormat).value(key);
        const QStringList c = v.metaType().id() == QMetaType::QStringList ? v.toStringList() : v.toString().split(u',');
        if (c.size() >= 3)
            return QColor(c[0].toInt(), c[1].toInt(), c[2].toInt()).name().toStdString();
    }
    return (r == u"negative" ? "#da4453" : r == u"neutral" ? "#f67400" : r == u"positive" ? "#27ae60" : "");
}

int fcq_single_instance(QApplication& app, rust::Str dir)
{
    QString name = u"fcq-" + QString::fromLatin1(QCryptographicHash::hash(QByteArray(dir.data(), static_cast<qsizetype>(dir.size())), QCryptographicHash::Sha1).toHex().left(16));
#ifdef Q_OS_UNIX
    // Not /tmp: tmpfiles ages old sockets out there, and other users can take the name.
    // Not QStandardPaths: it refuses a 0710 runtime folder (some systems make it so) for /tmp.
    if (const QString run = qEnvironmentVariable("XDG_RUNTIME_DIR"); !run.isEmpty())
        name = run + u'/' + name;
#endif
    QLocalSocket other;
    other.connectToServer(name);
    if (other.waitForConnected(1000)) {
#ifdef Q_OS_WIN
        AllowSetForegroundWindow(ASFW_ANY);
#endif
        // The launcher's token lets the first window take focus on Wayland.
        other.write(s_launchToken + '\n');
        other.waitForBytesWritten(1000);
        return 0;
    }
    // Left by a crash: nothing answers.
    QLocalServer::removeServer(name);
    auto* server = new QLocalServer(&app);
    server->setSocketOptions(QLocalServer::UserAccessOption);
    QObject::connect(server, &QLocalServer::newConnection, server, [server] {
        QLocalSocket* socket = server->nextPendingConnection();
        QObject::connect(socket, &QLocalSocket::readyRead, socket, [socket] {
            if (!socket->canReadLine())
                return;
            const QByteArray token = socket->readLine().trimmed();
            socket->deleteLater();
            if (!token.isEmpty())
                qputenv("XDG_ACTIVATION_TOKEN", token);
#ifdef FCQ_DEV
            qInfo().noquote() << "DEVSHOWN asked by another start";
#endif
            if (Tray* tray = Tray::current())
                emit tray->activated();
        });
    });
#ifdef FCQ_DEV
    if (qEnvironmentVariableIsSet("FCQ_DEV_NO_LISTEN"))
        return 2;
#endif
    if (!server->listen(name)) {
        qWarning() << "single instance:" << server->errorString();
        return 2;
    }
    return 1;
}

int fcq_exec(QApplication& app)
{
    return app.exec();
}

int fcq_tool_tip_delay()
{
    return int(QGuiApplication::styleHints()->toolTipWakeUpDelay().count());
}

// Qt reopens a popup window at every expose if it was opened while its parent wasn't exposed.
class OpenOnceExposed : public QObject {
public:
    using QObject::QObject;
    bool eventFilter(QObject* window, QEvent* event) override
    {
        if (event->type() == QEvent::Expose && static_cast<QWindow*>(window)->isExposed()) {
            window->removeEventFilter(this);
            deleteLater();
            parent()->setProperty("visible", true);
        }
        return false;
    }
};

void fcq_open_window(QObject* popup)
{
    const auto item = popup->property("parent").value<QQuickItem*>();
    QWindow* window = item ? item->window() : nullptr;
    if (window && window->isVisible() && !window->isExposed())
        window->installEventFilter(new OpenOnceExposed(popup));
    else
        popup->setProperty("visible", true);
}

bool fcq_has_theme_icon(rust::Str name)
{
    return QIcon::hasThemeIcon(QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size())));
}

bool fcq_own_icons()
{
    return s_ownIcons;
}

bool fcq_tint_icon(rust::Str name)
{
    return s_ownTheme || s_filledIcons.contains(QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size())));
}

void fcq_set_clipboard(rust::Str text)
{
    QGuiApplication::clipboard()->setText(QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size())));
}

rust::String fcq_translate(rust::Str context, rust::Str text, int n)
{
    return rust::String(QCoreApplication::translate(std::string(context).c_str(), std::string(text).c_str(), nullptr, n).toStdString());
}

rust::String fcq_clock(std::int64_t secs, rust::Str mode)
{
    const QTime time = QDateTime::fromSecsSinceEpoch(secs).time();
    const QLocale locale;
    const QString text = mode == "24" ? locale.toString(time, u"HH:mm")
        : mode == "12"                ? locale.toString(time, u"h:mm AP")
                                      : locale.toString(time, QLocale::ShortFormat);
    return rust::String(text.toStdString());
}

std::uint64_t fcq_free_space(rust::Str path)
{
    // -1 when unknown: as an unsigned it would read as exabytes free.
    return std::max<qint64>(0, QStorageInfo(QString::fromUtf8(path.data(), path.size())).bytesAvailable());
}

rust::String fcq_clipboard_text()
{
    return rust::String(QGuiApplication::clipboard()->text().toStdString());
}
