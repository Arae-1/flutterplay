// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lyricsservice.h"

#include "core/lyrics/lrcparser.h"

#include <QPointer>

namespace Araeplay
{
namespace
{
/// The best set of the structured lyrics: the first synced set, else the first set that has lines.
std::optional<Lyrics> chooseStructured(const QList<StructuredLyrics> &sets)
{
    const StructuredLyrics *best = nullptr;
    for (const StructuredLyrics &set : sets) {
        if (set.lines.isEmpty()) {
            continue;
        }
        if (set.synced) {
            best = &set;
            break;
        }
        if (!best) {
            best = &set;
        }
    }
    if (!best) {
        return std::nullopt;
    }
    Lyrics lyrics;
    lyrics.synced = best->synced;
    lyrics.lines = best->lines;
    return lyrics;
}

/// The text of the old call getLyrics. A server can give LRC text there.
std::optional<Lyrics> fromText(const QString &text)
{
    Lyrics lyrics;
    lyrics.lines = parseLrc(text);
    lyrics.synced = !lyrics.lines.isEmpty();
    if (!lyrics.synced) {
        lyrics.lines = splitPlainLyrics(text);
    }
    if (lyrics.lines.isEmpty()) {
        return std::nullopt;
    }
    return lyrics;
}
} // namespace

LyricsService::LyricsService(LrclibClient *lrclib, QObject *parent)
    : QObject(parent)
    , m_lrclib(lrclib)
{
}

void LyricsService::setClient(SubsonicClient *client)
{
    if (client != m_client) {
        m_client = client;
        m_cache.clear();
    }
}

void LyricsService::setLookupOnLrclib(bool enabled)
{
    if (enabled != m_lookupOnLrclib) {
        m_lookupOnLrclib = enabled;
        // The "none" entries are not true any more when lrclib.net can answer.
        m_cache.clear();
    }
}

void LyricsService::fetch(const LyricsRequest &request, QObject *context, Callback done)
{
    std::optional<Lyrics> cached;
    if (m_cache.lookup(request.songId, &cached)) {
        QMetaObject::invokeMethod(
            context,
            [cached = std::move(cached), done = std::move(done)]() {
                done(cached);
            },
            Qt::QueuedConnection);
        return;
    }
    if (!m_client) {
        finish(request, std::nullopt, false, context, done);
        return;
    }
    askServer(request, context, std::move(done));
}

void LyricsService::askServer(const LyricsRequest &request, QObject *context, Callback done)
{
    // The service is the context of the server call, so the cache keeps the result also when the caller is gone.
    auto handle = [this, request, context = QPointer<QObject>(context), done = std::move(done)](bool failed, std::optional<Lyrics> lyrics) {
        if (failed) {
            finish(request, std::nullopt, false, context, done);
        } else if (lyrics) {
            finish(request, std::move(lyrics), true, context, done);
        } else if (m_lookupOnLrclib) {
            askLrclib(request, context, done);
        } else {
            finish(request, std::nullopt, true, context, done);
        }
    };
    if (m_client->capabilities().songLyrics) {
        m_client->getLyricsBySongId(request.songId, this, [handle](ApiResult<QList<StructuredLyrics>> result) {
            handle(!result.ok(), result.ok() ? chooseStructured(result.value()) : std::nullopt);
        });
    } else {
        m_client->getLyrics(request.artist, request.title, this, [handle](ApiResult<QString> result) {
            handle(!result.ok(), result.ok() ? fromText(result.value()) : std::nullopt);
        });
    }
}

void LyricsService::askLrclib(const LyricsRequest &request, QObject *context, Callback done)
{
    const LrclibClient::Query query{request.artist, request.title, request.album, request.durationMs};
    m_lrclib->get(query, this, [this, request, context = QPointer<QObject>(context), done = std::move(done)](LrclibClient::Result result) {
        switch (result.status) {
        case LrclibClient::Status::Found:
            finish(request, std::move(result.lyrics), true, context, done);
            break;
        case LrclibClient::Status::NotFound:
            finish(request, std::nullopt, true, context, done);
            break;
        case LrclibClient::Status::Failed:
            finish(request, std::nullopt, false, context, done);
            break;
        }
    });
}

void LyricsService::finish(const LyricsRequest &request, std::optional<Lyrics> lyrics, bool cacheable, QObject *context, const Callback &done)
{
    if (cacheable) {
        m_cache.insert(request.songId, lyrics);
    }
    if (!context) {
        return;
    }
    QMetaObject::invokeMethod(
        context,
        [lyrics = std::move(lyrics), done]() {
            done(lyrics);
        },
        Qt::QueuedConnection);
}
} // namespace Araeplay
