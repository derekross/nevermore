#pragma once
// A disk cache for pictures QML loads over the network (avatars, emoji,
// post images), so they aren't downloaded again on every launch.

#include <QtCore/QString>
#include <QtQml/QQmlApplicationEngine>
#include <cstdint>

namespace nevermore {
// Give the engine's network layer a disk cache in `dir`, at most
// `max_bytes`. Call before loading QML.
void install_media_cache(QQmlApplicationEngine& engine, const QString& dir, std::int64_t max_bytes);
// Empty every cache made by install_media_cache (they live on QML's
// loader threads, so each is told on its own thread).
void clear_media_cache();
// Send all of Qt's network traffic (pictures QML loads) through a SOCKS5
// proxy, with names resolved by the proxy. Call before loading QML.
void set_socks_proxy(const QString& host, std::int32_t port);
}
