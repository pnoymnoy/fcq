#include <fcq/idle.h>

#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/qguiapplication_platform.h>
#include <QtQml/QQmlEngine>

#ifdef FCQ_IDLE_LINUX
#include <cstring>
#include <wayland-client.h>
#include "ext-idle-notify-v1-client-protocol.h"
// Last: Xlib's macros (None, Bool, Status) clash with Qt's names.
#include <X11/Xlib.h>
#include <X11/extensions/scrnsaver.h>
#elif defined(Q_OS_WIN)
#include <windows.h>
#pragma comment(lib, "user32")
#endif

namespace {
#ifdef FCQ_IDLE_LINUX
QNativeInterface::QWaylandApplication* wayland()
{
    return qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>();
}

ext_idle_notifier_v1* notifier()
{
    static ext_idle_notifier_v1* const n = []() -> ext_idle_notifier_v1* {
        auto* wl = wayland();
        if (!wl || !wl->display() || !wl->seat())
            return nullptr;
        wl_display* display = wl->display();
        // The registry on a queue of its own, so its roundtrip doesn't dispatch Qt's events.
        wl_event_queue* queue = wl_display_create_queue(display);
        auto* wrapper = static_cast<wl_display*>(wl_proxy_create_wrapper(display));
        wl_proxy_set_queue(reinterpret_cast<wl_proxy*>(wrapper), queue);
        wl_registry* registry = wl_display_get_registry(wrapper);
        ext_idle_notifier_v1* found = nullptr;
        static const wl_registry_listener listener = {
            [](void* data, wl_registry* r, uint32_t name, const char* iface, uint32_t) {
                if (std::strcmp(iface, ext_idle_notifier_v1_interface.name) == 0)
                    *static_cast<ext_idle_notifier_v1**>(data) = static_cast<ext_idle_notifier_v1*>(wl_registry_bind(r, name, &ext_idle_notifier_v1_interface, 1));
            },
            [](void*, wl_registry*, uint32_t) {},
        };
        wl_registry_add_listener(registry, &listener, &found);
        wl_display_roundtrip_queue(display, queue);
        wl_registry_destroy(registry);
        wl_proxy_wrapper_destroy(wrapper);
        if (found)
            wl_proxy_set_queue(reinterpret_cast<wl_proxy*>(found), nullptr);
        wl_event_queue_destroy(queue);
        return found;
    }();
    return n;
}

Display* x11()
{
    auto* x = qGuiApp->nativeInterface<QNativeInterface::QX11Application>();
    if (!x || !x->display())
        return nullptr;
    static const bool has = [x] {
        int event, error;
        return XScreenSaverQueryExtension(x->display(), &event, &error) != 0;
    }();
    return has ? x->display() : nullptr;
}
#endif
}

IdleWatch::IdleWatch(QObject* parent)
    : QObject(parent)
    , m_poll(new QTimer(this))
{
    m_poll->setInterval(2000);
    connect(m_poll, &QTimer::timeout, this, &IdleWatch::poll);
}

IdleWatch::~IdleWatch()
{
#ifdef FCQ_IDLE_LINUX
    if (m_notification)
        ext_idle_notification_v1_destroy(m_notification);
#endif
}

void IdleWatch::setMinutes(int minutes)
{
    if (minutes == m_minutes)
        return;
    m_minutes = minutes;
    emit minutesChanged();
    m_poll->stop();
#ifdef FCQ_IDLE_LINUX
    if (m_notification) {
        ext_idle_notification_v1_destroy(m_notification);
        m_notification = nullptr;
    }
#endif
    setIdle(false);
    if (m_minutes <= 0)
        return;
#ifdef FCQ_IDLE_LINUX
    if (auto* n = notifier()) {
        m_notification = ext_idle_notifier_v1_get_idle_notification(n, uint32_t(m_minutes) * 60000, wayland()->seat());
        static const ext_idle_notification_v1_listener listener = {
            [](void* self, ext_idle_notification_v1*) { static_cast<IdleWatch*>(self)->setIdle(true); },
            [](void* self, ext_idle_notification_v1*) { static_cast<IdleWatch*>(self)->setIdle(false); },
        };
        ext_idle_notification_v1_add_listener(m_notification, &listener, this);
        wl_display_flush(wayland()->display());
    } else if (x11()) {
        m_poll->start();
    }
#elif defined(Q_OS_WIN)
    m_poll->start();
#endif
}

void IdleWatch::poll()
{
#ifdef FCQ_IDLE_LINUX
    Display* d = x11();
    XScreenSaverInfo* info = XScreenSaverAllocInfo();
    if (d && info && XScreenSaverQueryInfo(d, DefaultRootWindow(d), info))
        setIdle(info->idle >= static_cast<unsigned long>(m_minutes) * 60000);
    XFree(info);
#elif defined(Q_OS_WIN)
    LASTINPUTINFO info { sizeof(info), 0 };
    if (GetLastInputInfo(&info))
        setIdle(GetTickCount() - info.dwTime >= DWORD(m_minutes) * 60000);
#endif
}

void IdleWatch::setIdle(bool idle)
{
    if (idle == m_idle)
        return;
    m_idle = idle;
    emit idleChanged();
}

bool fcq_idle_supported()
{
#ifdef FCQ_IDLE_LINUX
    return notifier() || x11();
#elif defined(Q_OS_WIN)
    return true;
#else
    return false;
#endif
}

void fcq_register_idle()
{
    qmlRegisterType<IdleWatch>("fcq.native", 1, 0, "IdleWatch");
}
