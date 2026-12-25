#include <fcq/dev.h>

#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QFile>
#include <QtCore/QHash>
#include <QtCore/QSet>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>

#include <algorithm>
#include <atomic>
#include <functional>
#include <utility>
#include <vector>

static QQuickWindow* lastWindow()
{
    QQuickWindow* target = nullptr;
    for (QWindow* w : QGuiApplication::topLevelWindows())
        if (auto* quick = qobject_cast<QQuickWindow*>(w); quick && quick->isVisible())
            target = quick;
    return target;
}

void fcq_dev_mouse(int what, double x, double y)
{
    QQuickWindow* w = lastWindow();
    if (!w)
        return;
    QPointF p(x, y);
    if (what == 4 || what == 5) {
        QWheelEvent wheel(p, w->mapToGlobal(p), QPoint(), QPoint(0, what == 5 ? 120 : -120), Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
        static QElapsedTimer clock;
        if (!clock.isValid())
            clock.start();
        wheel.setTimestamp(clock.elapsed());
        QCoreApplication::sendEvent(w, &wheel);
        return;
    }
    const bool press = what == 1 || what == 8, release = what == 3 || what == 9;
    const QEvent::Type type = press ? QEvent::MouseButtonPress : release ? QEvent::MouseButtonRelease : QEvent::MouseMove;
    const Qt::MouseButton button = what >= 8 ? Qt::MiddleButton : press || release ? Qt::LeftButton : Qt::NoButton;
    QMouseEvent ev(type, p, w->mapToGlobal(p), button, press ? button : Qt::NoButton, Qt::NoModifier);
    static ulong timestamp = 0;
    ev.setTimestamp(timestamp += 16);    // like a real mouse, ~60 events a second
    QCoreApplication::sendEvent(w, &ev);
}

void fcq_send_key(int key, int modifiers)
{
    QWindow* w = QGuiApplication::focusWindow();
    if (!w)
        w = lastWindow();
    if (w) {
        const bool letter = key >= Qt::Key_A && key <= Qt::Key_Z && !(modifiers & ~Qt::ShiftModifier);
        const QString text = letter ? QString(QChar(modifiers ? key : key + 32)) : QString();
        QKeyEvent press(QEvent::KeyPress, key, Qt::KeyboardModifiers(modifiers), text);
        QKeyEvent release(QEvent::KeyRelease, key, Qt::KeyboardModifiers(modifiers));
        QCoreApplication::sendEvent(w, &press);
        QCoreApplication::sendEvent(w, &release);
    }
}

static std::atomic<std::uint64_t> s_frames{0};

static void writeCensus(const QString& path)
{
    QHash<QString, int> counts;
    QSet<QObject*> seen;
    std::function<void(QObject*)> visit = [&](QObject* object) {
        if (seen.contains(object))
            return;
        seen.insert(object);
        QString name = QString::fromLatin1(object->metaObject()->className());
        for (auto marker : { u"_QMLTYPE_", u"_QML_" })
            if (const auto at = name.indexOf(marker); at > 0)
                name.truncate(at);
        ++counts[name];
        for (QObject* child : object->children())
            visit(child);
        if (auto* item = qobject_cast<QQuickItem*>(object))
            for (QQuickItem* child : item->childItems())
                visit(child);
    };
    for (QWindow* window : QGuiApplication::topLevelWindows())
        visit(window);
    std::vector<std::pair<int, QString>> sorted;
    for (auto it = counts.cbegin(); it != counts.cend(); ++it)
        sorted.emplace_back(it.value(), it.key());
    std::sort(sorted.begin(), sorted.end(), [](const auto& a, const auto& b) { return a.first > b.first; });
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return;
    file.write(QStringLiteral("%1 objects\n").arg(seen.size()).toUtf8());
    for (const auto& [count, name] : sorted)
        file.write(QStringLiteral("%1 %2\n").arg(count, 7).arg(name).toUtf8());
}

void fcq_count_frames()
{
    for (QWindow* window : QGuiApplication::topLevelWindows())
        if (auto* quick = qobject_cast<QQuickWindow*>(window))
            QObject::connect(quick, &QQuickWindow::frameSwapped, quick, [] { s_frames.fetch_add(1, std::memory_order_relaxed); }, Qt::DirectConnection);
    auto* census = new QTimer(qApp);
    QObject::connect(census, &QTimer::timeout, [path = qEnvironmentVariable("FCQ_STATS") + u".census"] { writeCensus(path); });
    census->start(10000);
}

std::uint64_t fcq_frames() { return s_frames.load(std::memory_order_relaxed); }

bool fcq_grab_window(rust::Str path)
{
    QQuickWindow* target = lastWindow();
    return target && target->grabWindow().save(QString::fromUtf8(path.data(), static_cast<qsizetype>(path.size())));
}
