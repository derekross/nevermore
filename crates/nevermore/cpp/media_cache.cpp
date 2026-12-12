#include "nevermore/cpp/media_cache.h"

#include <QtNetwork/QNetworkProxy>

#include <QtCore/QList>
#include <QtCore/QMetaObject>
#include <QtCore/QMutex>
#include <QtCore/QPointer>
#include <QtNetwork/QNetworkAccessManager>
#include <QtNetwork/QNetworkDiskCache>
#include <QtQml/QQmlNetworkAccessManagerFactory>

namespace {
QMutex caches_lock;
QList<QPointer<QNetworkDiskCache>> caches;

class CachingFactory : public QQmlNetworkAccessManagerFactory {
public:
    CachingFactory(QString dir, qint64 max) : dir_(std::move(dir)), max_(max) {}
    // QML makes one manager per thread that loads things.
    QNetworkAccessManager* create(QObject* parent) override {
        auto* nam = new QNetworkAccessManager(parent);
        auto* cache = new QNetworkDiskCache(nam);
        cache->setCacheDirectory(dir_);
        cache->setMaximumCacheSize(max_);
        nam->setCache(cache);
        QMutexLocker lock(&caches_lock);
        caches.append(QPointer<QNetworkDiskCache>(cache));
        return nam;
    }

private:
    QString dir_;
    qint64 max_;
};
}

namespace nevermore {
void install_media_cache(QQmlApplicationEngine& engine, const QString& dir, std::int64_t max_bytes) {
    // The engine doesn't own the factory; it lives as long as the app.
    static CachingFactory* factory = nullptr;
    if (factory) return;
    factory = new CachingFactory(dir, static_cast<qint64>(max_bytes));
    engine.setNetworkAccessManagerFactory(factory);
}

void clear_media_cache() {
    QMutexLocker lock(&caches_lock);
    for (const auto& cache : caches) {
        if (cache) QMetaObject::invokeMethod(cache.data(), "clear", Qt::QueuedConnection);
    }
}

void set_socks_proxy(const QString& host, std::int32_t port)
{
    QNetworkProxy proxy(QNetworkProxy::Socks5Proxy, host, static_cast<quint16>(port));
    proxy.setCapabilities(proxy.capabilities() | QNetworkProxy::HostNameLookupCapability);
    QNetworkProxy::setApplicationProxy(proxy);
}
}
