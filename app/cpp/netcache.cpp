#include <fcq/netcache.h>

#include <QtCore/QHash>
#include <QtCore/QMutex>
#include <QtCore/QPointer>
#include <QtCore/QSet>
#include <QtCore/QStringList>
#include <QtCore/QUrlQuery>
#include <QtCore/QEventLoop>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkDiskCache>
#include <QtNetwork/QNetworkReply>
#include <QtQml/QQmlNetworkAccessManagerFactory>

#include <functional>
#include <memory>

namespace {

QString s_dir;
qint64 s_max = 0;
QMutex s_mutex;
QSet<QUrl> s_revalidated; // URLs already checked this session (shared by all loader threads)
// Link previews' media QML may load: addresses on our local proxy, which fetches with the site's
// headers and refuses local addresses. It keeps its last 200 (KEEP, proxy.rs), so older ones are
// dead and go here too.
QSet<QUrl> s_previews;
QList<QUrl> s_previewOrder;
constexpr qsizetype kKeepPreviews = 200;

bool allowedHost(const QUrl& url)
{
    static const QStringList allowed = {
        QStringLiteral("static.f-list.net"), QStringLiteral("www.f-list.net"), QStringLiteral("f-list.net"),
    };
    return allowed.contains(url.host().toLower());
}

QString fromRust(rust::Str s)
{
    return QString::fromUtf8(s.data(), static_cast<qsizetype>(s.size()));
}

// F-List serves nothing else.
bool knownImage(const QByteArray& b)
{
    const auto at = [&b](qsizetype i, const char* magic) { return b.mid(i).startsWith(magic); };
    return at(0, "\x89PNG") || at(0, "\xff\xd8\xff") || at(0, "GIF8") || (at(0, "RIFF") && at(8, "WEBP"));
}

QUrl devUrl(const QUrl& url)
{
#ifdef FCQ_DEV
    static const QString devStatic = qEnvironmentVariable("FCQ_STATIC");
    if (!devStatic.isEmpty() && url.host() == u"static.f-list.net" && url.path().startsWith(u"/images/"))
        return QUrl(devStatic + url.path(QUrl::FullyEncoded).mid(8));
#endif
    return url;
}

bool firstUseThisSession(const QUrl& url)
{
    QMutexLocker lock(&s_mutex);
    if (s_revalidated.contains(url))
        return false;
    if (s_revalidated.size() >= 10000)
        s_revalidated.clear();
    s_revalidated.insert(url);
    return true;
}

// A reply passed on once complete and readable again: QMovie (AnimatedImage) rewinds to loop a GIF,
// which a network reply can't. `again` repeats the request if `real` fails.
class BufferedReply : public QNetworkReply {
public:
    BufferedReply(QNetworkReply* real, QObject* parent, std::function<QNetworkReply*()> again = {}, bool fromFList = true)
        : QNetworkReply(parent), m_fromFList(fromFList)
    {
        setUrl(real->url());
        setOperation(QNetworkAccessManager::GetOperation);
        follow(real, std::move(again));
    }
    // A load QML gave up on stops downloading: the real reply's finished() ends this one, without
    // the retry.
    void abort() override
    {
        m_aborted = true;
        if (m_real)
            m_real->abort();
    }
    bool isSequential() const override { return false; }
    qint64 size() const override { return m_data.size(); }

protected:
    qint64 readData(char* data, qint64 max) override
    {
        const qint64 n = qMax(qint64(0), qMin(max, qint64(m_data.size()) - pos()));
        memcpy(data, m_data.constData() + pos(), n);
        return n;
    }

private:
    void follow(QNetworkReply* real, std::function<QNetworkReply*()> again)
    {
        m_real = real;
        m_data.clear();
        real->setParent(this);
        real->setReadBufferSize(1 << 20);
        connect(real, &QNetworkReply::readyRead, this, [this, real] {
            m_data += real->readAll();
            if (m_data.size() > kMaxBytes) {
                m_tooBig = true;
                real->abort();
            }
        });
        connect(real, &QNetworkReply::finished, this, [this, real, again] {
            if (real->error() != NoError && again && !m_aborted && !m_tooBig) {
                real->deleteLater();
                return follow(again(), {});
            }
            if (real->error() == NoError)
                m_data += real->readAll();
            if (real->error() != NoError || m_tooBig || (m_fromFList && !knownImage(m_data)))
                m_data.clear();
            if (m_data.isEmpty()) {
                setError(real->error() == NoError ? ContentNotFoundError : real->error(), real->errorString());
                emit errorOccurred(error());
            } else {
                setAttribute(QNetworkRequest::HttpStatusCodeAttribute, 200);
            }
            open(QIODevice::ReadOnly);
            setFinished(true);
            emit metaDataChanged();
            emit readyRead();
            emit finished();
        });
    }

    static constexpr qsizetype kMaxBytes = 25 << 20;
    QByteArray m_data;
    QPointer<QNetworkReply> m_real;
    bool m_aborted = false;
    bool m_tooBig = false;
    bool m_fromFList;
};

class CachingNam : public QNetworkAccessManager {
public:
    explicit CachingNam(QObject* parent) : QNetworkAccessManager(parent)
    {
        // One manager per loader thread, each with its own cache object on the same directory (as
        // Qt's factory example).
        if (s_dir.isEmpty())
            return; // no usable folder: no disk cache, the rules below still apply
        auto* cache = new QNetworkDiskCache(this);
        cache->setCacheDirectory(s_dir);
        cache->setMaximumCacheSize(s_max);
        setCache(cache);
    }
    // Qt's destructor would delete a BufferedReply's inner reply a second time without deleting the wrapper.
    ~CachingNam() override { qDeleteAll(findChildren<QNetworkReply*>(Qt::FindDirectChildrenOnly)); }

protected:
    // A redirect is followed only to F-List's hosts (none from the preview proxy). Qt follows
    // redirects without asking here.
    QNetworkReply* fetch(Operation op, QNetworkRequest req, QIODevice* data)
    {
        req.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::UserVerifiedRedirectPolicy);
        const bool fromFList = allowedHost(req.url());
        req.setHeader(QNetworkRequest::UserAgentHeader, QGuiApplication::applicationDisplayName() + u'/' + QCoreApplication::applicationVersion());
        QNetworkReply* reply = QNetworkAccessManager::createRequest(op, req, data);
        connect(reply, &QNetworkReply::redirected, reply, [reply, fromFList](const QUrl& to) {
            if (fromFList && to.scheme() == u"https" && allowedHost(to))
                emit reply->redirectAllowed();
            else
                reply->abort();
        });
        return reply;
    }

    QNetworkReply* createRequest(Operation op, const QNetworkRequest& original, QIODevice* data) override
    {
        const QString scheme = original.url().scheme();
        if (op != GetOperation || (scheme != u"http" && scheme != u"https"))
            return QNetworkAccessManager::createRequest(op, original, data);

        // QML only needs F-List's own images: refusing other hosts keeps stray rich text from
        // leaking the IP to a third party.
        if (!allowedHost(original.url())) {
            bool preview;
            {
                QMutexLocker lock(&s_mutex);
                preview = s_previews.contains(original.url());
            }
            if (!preview)
                return QNetworkAccessManager::createRequest(op, QNetworkRequest(QUrl(QStringLiteral("blocked:"))), data);
            QNetworkRequest req(original);
            req.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::AlwaysNetwork);
            req.setAttribute(QNetworkRequest::CacheSaveControlAttribute, false);
            return new BufferedReply(fetch(op, req, data), this, {}, false);
        }

        QNetworkRequest req(original);
        QUrl url = req.url();
        // Always encrypted: which avatars and images are viewed is nobody else's business.
        if (url.scheme() == u"http")
            url.setScheme(QStringLiteral("https"));
        url = devUrl(url);
        req.setUrl(url);
        QUrlQuery query(url);
        if (query.hasQueryItem(QStringLiteral("fcq-refresh"))) {
            query.removeQueryItem(QStringLiteral("fcq-refresh"));
            url.setQuery(query);
            req.setUrl(url);
            if (cache())
                cache()->remove(url);
            firstUseThisSession(url);
            req.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::PreferNetwork);
            return new BufferedReply(fetch(op, req, data), this);
        }

        const bool first = firstUseThisSession(url);
        // Buffered like every reply here: a GIF (a profile's gallery) loops only on one it can
        // rewind.
        if (!cache() || !cache()->metaData(url).isValid())
            return new BufferedReply(fetch(op, req, data), this);
        if (first) {
            QNetworkRequest check(url);
            check.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::PreferNetwork);
            QNetworkReply* bg = fetch(op, check, nullptr);
            connect(bg, &QNetworkReply::finished, bg, &QObject::deleteLater);
        }
        // Drawn from the cache at once, however old: after F-List's 5 minutes Qt would revalidate
        // before each draw, and an "unchanged" answer for a copy the full cache dropped came back
        // empty. A copy dropped before it's read comes from the network.
        QNetworkRequest network(req);
        req.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::AlwaysCache);
        return new BufferedReply(fetch(op, req, data), this,
                                 [this, network] { return fetch(GetOperation, network, nullptr); });
    }
};

class Factory : public QQmlNetworkAccessManagerFactory {
public:
    QNetworkAccessManager* create(QObject* parent) override { return new CachingNam(parent); }
};

} // namespace

void fcq_allow_preview(rust::Str url)
{
    QMutexLocker lock(&s_mutex);
    const QUrl u(fromRust(url));
    if (s_previews.contains(u))
        return;
    s_previews.insert(u);
    s_previewOrder.append(u);
    if (s_previewOrder.size() > kKeepPreviews)
        s_previews.remove(s_previewOrder.takeFirst());
}

void fcq_install_network_cache(QQmlEngine& engine, rust::Str dir, std::int64_t max_bytes)
{
    static Factory factory; // must outlive the engine
    s_dir = fromRust(dir);
    s_max = max_bytes;
    engine.setNetworkAccessManagerFactory(&factory);
}

QUrl fcq_avatar_url(const QString& name)
{
    return QUrl(QStringLiteral("https://static.f-list.net/images/avatar/") + name.toLower() + QStringLiteral(".png"));
}

QByteArray fcq_export_image(rust::Str url, bool download)
{
    const QUrl original(fromRust(url));
    QByteArray bytes;
    if (!s_dir.isEmpty()) {
        QNetworkDiskCache cache;
        cache.setCacheDirectory(s_dir);
        std::unique_ptr<QIODevice> data(cache.data(devUrl(original)));
        if (data)
            bytes = data->readAll();
    }
    if (bytes.isEmpty() && download && allowedHost(original)) {
        CachingNam nam(nullptr);
        QEventLoop loop;
        std::unique_ptr<QNetworkReply> reply(nam.get(QNetworkRequest(original)));
        QObject::connect(reply.get(), &QNetworkReply::finished, &loop, &QEventLoop::quit);
        QTimer::singleShot(30000, &loop, &QEventLoop::quit);
        if (!reply->isFinished())
            loop.exec();
        if (reply->isFinished() && reply->error() == QNetworkReply::NoError)
            bytes = reply->readAll();
    }
    return bytes;
}

QImage fcq_cached_avatar(const QString& name)
{
    if (s_dir.isEmpty())
        return QImage();
    QNetworkDiskCache cache;
    cache.setCacheDirectory(s_dir);
    std::unique_ptr<QIODevice> data(cache.data(devUrl(fcq_avatar_url(name))));
    return data ? QImage::fromData(data->readAll()) : QImage();
}
