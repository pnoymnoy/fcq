#include <fcq/eicon.h>

#include <QtCore/QBuffer>
#include <QtCore/QCache>
#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QPointer>
#include <QtCore/QThreadPool>
#include <QtCore/QTimer>
#include <QtGui/QImageReader>
#include <QtGui/QPainter>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkReply>
#include <QtQuick/QQuickWindow>
#include <QtQml/QQmlEngine>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstring>
#include <memory>
#include <utility>

struct EiconFrames {
    QList<QImage> images;
    QList<qint64> ends; // when each frame ends, in ms into a loop
    bool loading = true;
    QList<QPointer<EiconImage>> waiting;

    int frameAt(qint64 now) const
    {
        if (images.size() < 2)
            return 0;
        return int(std::upper_bound(ends.begin(), ends.end(), now % ends.last()) - ends.begin());
    }
    qint64 untilNext(qint64 now) const { return ends[frameAt(now)] - now % ends.last(); }
};

namespace {

constexpr int kShownSide = 50;
constexpr int kMaxFrames = 500;
// Frame changes land on a shared grid, so eicons redraw the window at most 20 times a second. A
// faster GIF skips frames but keeps its speed.
constexpr qint64 kGridMs = 50;
constexpr qint64 kRecheckMs = 250;
// Past this many decoded bytes, new ones keep one frame to prevent memory ballooning.
constexpr qint64 kBudget = 256 << 20;
std::atomic<qint64> s_decoded = 0;

void decode(const QByteArray& data, int side, QList<QImage>& images, QList<qint64>& ends)
{
    QBuffer buffer;
    buffer.setData(data);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer);
    qint64 t = 0;
    const int most = s_decoded > kBudget ? 1 : kMaxFrames;
    while (images.size() < most) {
        QImage image = reader.read();
        if (image.isNull())
            break;
        // Browsers show frames meant to take (almost) no time for 100 ms.
        int delay = reader.nextImageDelay();
        if (delay <= 10)
            delay = 100;
        // Square, as F-Chat shows every eicon (a 50 px box): one that isn't is stretched.
        if (image.width() > side || image.height() > side)
            image = image.scaled(side, side, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
        images.append(image.convertToFormat(QImage::Format_ARGB32_Premultiplied));
        ends.append(t += delay);
    }
    // All frames in one block: freed, a large one goes back to the system; frame-sized blocks
    // stayed as allocator holes.
    qsizetype total = 0;
    for (const QImage& image : images)
        total += image.sizeInBytes();
    if (images.size() < 2)
        return;
    s_decoded += total;
    const std::shared_ptr<uchar[]> block(new uchar[total], [total](uchar* p) {
        s_decoded -= total;
        delete[] p;
    });
    uchar* at = block.get();
    for (QImage& image : images) {
        std::memcpy(at, image.constBits(), image.sizeInBytes());
        image = QImage(at, image.width(), image.height(), image.bytesPerLine(), image.format(),
                       [](void* ref) { delete static_cast<std::shared_ptr<uchar[]>*>(ref); },
                       new std::shared_ptr<uchar[]>(block));
        at += image.sizeInBytes();
    }
}

class Clock : public QObject {
public:
    explicit Clock(QObject* parent) : QObject(parent)
    {
        m_epoch.start();
        m_timer.setSingleShot(true);
        m_timer.setTimerType(Qt::PreciseTimer);
        connect(&m_timer, &QTimer::timeout, this, &Clock::tick);
    }
    qint64 now() const { return m_epoch.elapsed(); }
    void add(EiconImage* item)
    {
        m_items.insert(item);
        m_timer.start(0);
    }
    void remove(EiconImage* item) { m_items.remove(item); }

private:
    void tick()
    {
        const qint64 t = now() / kGridMs * kGridMs;
        qint64 next = kRecheckMs;
        for (EiconImage* item : std::as_const(m_items))
            next = std::min(next, item->advance(t));
        if (!m_items.isEmpty()) {
            const qint64 at = (t + next + kGridMs - 1) / kGridMs * kGridMs;
            m_timer.start(int(std::max<qint64>(at - now(), 1)));
        }
    }

    QElapsedTimer m_epoch;
    QTimer m_timer;
    QSet<EiconImage*> m_items;
};

QPointer<Clock> s_clock;

Clock* theClock()
{
    if (!s_clock)
        s_clock = new Clock(QCoreApplication::instance());
    return s_clock;
}

// Two at a time: each thread leaves an allocator pool behind, holding freed memory.
QThreadPool* decoders()
{
    static QThreadPool* pool = [] {
        auto* p = new QThreadPool(QCoreApplication::instance());
        p->setMaxThreadCount(2);
        return p;
    }();
    return pool;
}

using Key = QPair<QUrl, int>;
QHash<Key, std::weak_ptr<EiconFrames>> s_live;
QCache<Key, std::shared_ptr<EiconFrames>> s_recent(32 * 1024); // cost: KB

// Through QML's network access, so the disk cache and the F-List-only rule apply.
std::shared_ptr<EiconFrames> framesFor(const QUrl& url, int side, QQmlEngine* engine)
{
    const Key key{url, side};
    if (auto frames = s_live.value(key).lock())
        return frames;
    static int added = 0;
    if (++added % 256 == 0)
        s_live.removeIf([](decltype(s_live)::iterator e) { return e.value().expired(); });
    auto frames = std::make_shared<EiconFrames>();
    s_live.insert(key, frames);
    QNetworkReply* reply = engine->networkAccessManager()->get(QNetworkRequest(url));
    std::weak_ptr<EiconFrames> weak = frames;
    QObject::connect(reply, &QNetworkReply::finished, reply, [reply, weak, key] {
        reply->deleteLater();
        const QByteArray data = reply->error() == QNetworkReply::NoError ? reply->readAll() : QByteArray();
        decoders()->start([data, weak, key] {
            if (weak.expired())
                return;
            QList<QImage> images;
            QList<qint64> ends;
            decode(data, key.second, images, ends);
            QCoreApplication* app = QCoreApplication::instance();
            if (!app)
                return;
            QMetaObject::invokeMethod(app, [weak, key, images, ends] {
                auto frames = weak.lock();
                if (!frames)
                    return;
                frames->images = images;
                frames->ends = ends;
                frames->loading = false;
                qint64 bytes = 0;
                for (const QImage& image : images)
                    bytes += image.sizeInBytes();
                if (images.isEmpty())
                    s_live.remove(key);
                else
                    s_recent.insert(key, new std::shared_ptr<EiconFrames>(frames), int(bytes / 1024) + 1);
                for (const auto& item : std::exchange(frames->waiting, {}))
                    if (item)
                        item->loaded();
            }, Qt::QueuedConnection);
        });
    });
    return frames;
}

} // namespace

EiconImage::EiconImage(QQuickItem* parent) : QQuickPaintedItem(parent) {}

EiconImage::~EiconImage()
{
    if (s_clock)
        s_clock->remove(this);
}

void EiconImage::setSource(const QUrl& source)
{
    if (source == m_source)
        return;
    m_source = source;
    emit sourceChanged();
    if (isComponentComplete())
        load();
}

void EiconImage::componentComplete()
{
    QQuickPaintedItem::componentComplete();
    load();
}

// At the drawn size: Qt decodes at full size and leaves scaling to the app. A move to another
// screen reloads.
void EiconImage::itemChange(ItemChange change, const ItemChangeData& value)
{
    QQuickPaintedItem::itemChange(change, value);
    if ((change == ItemSceneChange || change == ItemDevicePixelRatioHasChanged) && isComponentComplete())
        load();
}

bool EiconImage::ready() const { return m_frames && !m_frames->loading; }

void EiconImage::load()
{
    const int side = window() ? int(std::ceil(kShownSide * window()->effectiveDevicePixelRatio())) : 0;
    if (m_frames && side == m_side && m_source == m_loaded)
        return;
    m_side = side;
    m_loaded = m_source;
    if (s_clock)
        s_clock->remove(this);
    m_frame = -1;
    m_frames.reset();
    if (QQmlEngine* engine = qmlEngine(this); engine && side > 0 && !m_source.isEmpty())
        m_frames = framesFor(m_source, side, engine);
    if (ready())
        return loaded();
    if (m_frames)
        m_frames->waiting.append(this);
    update();
}

void EiconImage::loaded()
{
    if (!ready())
        return; // loaded for a source this has since left
    if (m_frames->images.size() > 1)
        theClock()->add(this);
    m_frame = m_frames->frameAt(theClock()->now());
    update();
    emit frameSizeChanged();
}

QSize EiconImage::frameSize() const
{
    return ready() && !m_frames->images.isEmpty() ? m_frames->images.first().size() : QSize();
}

static bool onScreen(const QQuickItem* item)
{
    const QQuickWindow* window = item->window();
    if (!item->isVisible() || !window || !window->isExposed())
        return false;
    const QRectF rect = item->mapRectToScene(item->boundingRect());
    if (!rect.intersects(QRectF(QPointF(0, 0), window->size())))
        return false;
    for (const QQuickItem* p = item->parentItem(); p; p = p->parentItem())
        if (p->clip() && !rect.intersects(p->mapRectToScene(p->boundingRect())))
            return false;
    return true;
}

qint64 EiconImage::advance(qint64 now)
{
    if (!onScreen(this))
        return kRecheckMs;
    const int frame = m_frames->frameAt(now);
    if (frame != m_frame) {
        m_frame = frame;
        update();
    }
    return m_frames->untilNext(now);
}

void EiconImage::paint(QPainter* painter)
{
    if (!m_frames || m_frame < 0 || m_frame >= m_frames->images.size())
        return;
    painter->setRenderHint(QPainter::SmoothPixmapTransform);
    painter->drawImage(boundingRect(), m_frames->images.at(m_frame));
}

void fcq_register_eicon_image()
{
    qmlRegisterType<EiconImage>("fcq.native", 1, 0, "EiconImage");
}
