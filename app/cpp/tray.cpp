#include <fcq/tray.h>

#include <fcq/netcache.h>

#include <QtCore/QDebug>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkReply>
#include <QtGui/QPixmap>
#include <QtQml/QQmlEngine>
#include <QtWidgets/QMenu>
#include <QtWidgets/QSystemTrayIcon>

#if defined(Q_OS_UNIX) && !defined(Q_OS_MACOS)
#define FCQ_NOTIFY_DBUS
#include <QtDBus/QDBusArgument>
#include <QtDBus/QDBusConnection>
#include <QtDBus/QDBusMessage>
#include <QtDBus/QDBusMetaType>
#include <QtDBus/QDBusPendingCallWatcher>
#include <QtDBus/QDBusPendingReply>

namespace {
const QString service = QStringLiteral("org.freedesktop.Notifications");
const QString path = QStringLiteral("/org/freedesktop/Notifications");

struct NotifyImage {
    QImage image;
};
QDBusArgument& operator<<(QDBusArgument& a, const NotifyImage& n)
{
    const QImage i = n.image.convertToFormat(QImage::Format_RGBA8888);
    a.beginStructure();
    a << i.width() << i.height() << int(i.bytesPerLine()) << true << 8 << 4
      << QByteArray(reinterpret_cast<const char*>(i.constBits()), i.sizeInBytes());
    a.endStructure();
    return a;
}
const QDBusArgument& operator>>(const QDBusArgument& a, NotifyImage&) { return a; }
}
Q_DECLARE_METATYPE(NotifyImage)
#endif

Tray::Tray(QObject* parent)
    : QObject(parent)
    , m_tray(new QSystemTrayIcon(this))
    , m_menu(new QMenu)
{
    s_current = this;
    m_menu->addAction(tr("Show"), this, &Tray::showRequested);
    m_menu->addAction(tr("Quit"), this, &Tray::quitRequested);
    m_tray->setContextMenu(m_menu);
    connect(m_tray, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
        if (reason != QSystemTrayIcon::Context)
            emit activated();
    });
    connect(m_tray, &QSystemTrayIcon::messageClicked, this, &Tray::messageClicked);
    // The lone Q at every size: a tray slot is small at any scale (22 px is 33 on a 1.5x screen)
    // and the window icon's 32 px and up is the word, which doesn't read there.
    QIcon icon;
    for (const char* file : { "fcq-16", "fcq-22", "fcq-small-32", "fcq-small-44" })
        icon.addFile(QStringLiteral(":/qt/qml/fcq/icons/%1.png").arg(QLatin1StringView(file)));
    m_tray->setIcon(icon);
    m_tray->show();
#ifdef FCQ_NOTIFY_DBUS
    qDBusRegisterMetaType<NotifyImage>();
    QDBusConnection bus = QDBusConnection::sessionBus();
    bus.connect(service, path, service, QStringLiteral("ActivationToken"), this, SLOT(activationToken(uint, QString)));
    bus.connect(service, path, service, QStringLiteral("ActionInvoked"), this, SLOT(actionInvoked(uint, QString)));
    bus.connect(service, path, service, QStringLiteral("NotificationClosed"), this, SLOT(notificationClosed(uint, uint)));
#endif
    // The icon (a child, else deleted after this) goes first: it still points at its menu.
    connect(this, &QObject::destroyed, [tray = m_tray, menu = m_menu] { s_current = nullptr; delete tray; delete menu; });
}

bool Tray::available() const { return QSystemTrayIcon::isSystemTrayAvailable(); }

QString Tray::tooltip() const { return m_tray->toolTip(); }

void Tray::setTooltip(const QString& tip) { m_tray->setToolTip(tip); }

void Tray::showMessage(const QString& title, const QString& body, const QString& avatar)
{
    auto show = [this, title, body](const QImage& image) {
#ifdef FCQ_DEV
        if (qEnvironmentVariableIsSet("FCQ_DEV_LOGIN"))
            qInfo().noquote() << "DEVNOTIFY" << title << "avatar" << image.width() << "x" << image.height() << "body" << body;
#endif
        notify(title, body, image);
    };
    const QImage cached = avatar.isEmpty() ? QImage() : fcq_cached_avatar(avatar);
    QQmlEngine* engine = qmlEngine(this);
    if (avatar.isEmpty() || !cached.isNull() || !engine)
        return show(cached);
    QNetworkRequest request(fcq_avatar_url(avatar));
    request.setTransferTimeout(2000);
    QNetworkReply* reply = engine->networkAccessManager()->get(request);
    connect(reply, &QNetworkReply::finished, this, [reply, show] {
        show(reply->error() == QNetworkReply::NoError ? QImage::fromData(reply->readAll()) : QImage());
        reply->deleteLater();
    });
}

void Tray::activationToken(uint id, const QString& token)
{
    if (m_shown.contains(id))
        qputenv("XDG_ACTIVATION_TOKEN", token.toUtf8());
}

void Tray::actionInvoked(uint id, const QString&)
{
    if (!m_shown.contains(id))
        return;
#ifdef FCQ_DEV
    qInfo().noquote() << "DEVNOTIFYCLICK" << qgetenv("XDG_ACTIVATION_TOKEN");
#endif
    emit messageClicked();
}

void Tray::notificationClosed(uint id, uint) { m_shown.remove(id); }

void Tray::notify(const QString& title, const QString& body, const QImage& image)
{
    const auto fallback = [this, title, body, image] {
        // Qt names the sender by the application name (the id; Plasma showed "Fcq"): pass the
        // display name.
        const QString id = QCoreApplication::applicationName();
        QCoreApplication::setApplicationName(QGuiApplication::applicationDisplayName());
        if (image.isNull())
            m_tray->showMessage(title, body, QSystemTrayIcon::Information, 10000);
        else
            m_tray->showMessage(title, body, QIcon(QPixmap::fromImage(image)), 10000);
        QCoreApplication::setApplicationName(id);
    };
#ifdef FCQ_NOTIFY_DBUS
    if (QGuiApplication::platformName() == u"offscreen" && !qEnvironmentVariableIsSet("FCQ_TEST_NOTIFY_BUS"))
        return;
    QVariantMap hints;
    hints[QStringLiteral("urgency")] = QVariant::fromValue(uchar(1)); // normal
    hints[QStringLiteral("desktop-entry")] = QGuiApplication::desktopFileName();
    if (!image.isNull())
        hints[QStringLiteral("image-data")] = QVariant::fromValue(NotifyImage { image.width() > 128 || image.height() > 128 ? image.scaled(128, 128, Qt::KeepAspectRatio, Qt::SmoothTransformation) : image });
    QDBusMessage call = QDBusMessage::createMethodCall(service, path, service, QStringLiteral("Notify"));
    // The spec lets the body render markup (the summary is plain text): remote text must stay text.
    // &, < and > are special; quotes show as they are. (Qt's own tray message, the fallback and
    // Windows'/macOS's way, takes plain text.)
    QString markup = body;
    markup.replace(u'&', QStringLiteral("&amp;")).replace(u'<', QStringLiteral("&lt;")).replace(u'>', QStringLiteral("&gt;"));
    call << QGuiApplication::applicationDisplayName() << uint(0) << QGuiApplication::desktopFileName() << title << markup
         << QStringList { QStringLiteral("default"), tr("Open") } << hints << -1;
    auto* watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher, fallback] {
        QDBusPendingReply<uint> reply = *watcher;
        if (reply.isError())
            fallback();
        else
            m_shown.insert(reply.value());
        watcher->deleteLater();
    });
#else
    fallback();
#endif
}

void fcq_register_tray()
{
    qmlRegisterType<Tray>("fcq.native", 1, 0, "Tray");
}
