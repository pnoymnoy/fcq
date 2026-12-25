// Stale-while-revalidate: cached copies draw at once, the first use of a URL per session sends a
// background conditional request; `fcq-refresh` in its query forces a download. Only F-List hosts
// are reachable, plus link previews on the local proxy (fcq_allow_preview).
#pragma once

#include <QtGui/QImage>
#include <QtQml/QQmlEngine>
#include <cstdint>

#include "rust/cxx.h"

void fcq_install_network_cache(QQmlEngine& engine, rust::Str dir, std::int64_t max_bytes);

void fcq_allow_preview(rust::Str url);

QUrl fcq_avatar_url(const QString& name);

// For worker threads. Blocks.
QByteArray fcq_export_image(rust::Str url, bool download);

QImage fcq_cached_avatar(const QString& name);
