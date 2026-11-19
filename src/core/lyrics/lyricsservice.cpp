// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lyricsservice.h"

#include "core/lyrics/lrcparser.h"

#include <QPointer>

#include <algorithm>
#include <utility>

namespace Araeplay
{
namespace
{
int structuredScore(const StructuredLyrics &set)
{
    const bool isMain = set.kind.isEmpty() || set.kind == QLatin1String("main");
    const bool hasCues = std::any_of(set.lines.cbegin(), set.lines.cend(), [](const LyricLine &line) {
        return !line.cues.isEmpty();
    });
    if (set.synced) {
        if (isMain) {
            return hasCues ? 4 : 3;
        }
        return 2;
    }
    return isMain ? 1 : 0;
}

/// The best set of the structured lyrics: synced main with word cues, synced main, other synced non-translation, then unsynced.
std::optional<Lyrics> chooseStructured(const QList<StructuredLyrics> &sets)
{
    const StructuredLyrics *best = nullptr;
    int bestScore = -1;
    for (const StructuredLyrics &set : sets) {
        if (set.lines.isEmpty() || set.kind == QLatin1String("translation")) {
            continue;
        }
        const int score = structuredScore(set);
        if (score > bestScore) {
            bestScore = score;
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
        ++m_generation;
        m_cache.clear();
    }
}

void LyricsService::setLookupOnLrclib(bool enabled)
{
    if (enabled != m_lookupOnLrclib) {
        m_lookupOnLrclib = enabled;
        ++m_generation;
        // The "none" entries are not true any more when lrclib.net can answer.
        m_cache.clear();
    }
}

void LyricsService::setLocalSource(LocalSource source)
{
    m_localSource = std::move(source);
}

void LyricsService::fetch(const LyricsRequest &request, QObject *context, Callback done)
{
    std::optional<Lyrics> cached;
    if (m_cache.lookup(request.songId, &cached)) {
        QMetaObject::invokeMethod(
            context,
            [result = cached ? LyricsResult::found(*cached) : LyricsResult::notFound(), done = std::move(done)]() {
                done(result);
            },
            Qt::QueuedConnection);
        return;
    }
    const quint64 generation = m_generation;
    if (!m_localSource) {
        askServer(request, generation, context, std::move(done));
        return;
    }
    m_localSource(request.songId, this, [this, request, generation, context = QPointer<QObject>(context), done = std::move(done)](std::optional<LyricsResult> local) {
        if (!context) {
            return;
        }
        if (local) {
            finish(request, generation, std::move(*local), context, done);
        } else {
            askServer(request, generation, context, done);
        }
    });
}

void LyricsService::whenExtensionsKnown(std::function<void()> proceed)
{
    if (m_client->capabilitiesDetected()) {
        proceed();
        return;
    }
    m_waitingForExtensions.append(std::move(proceed));
    if (m_readingExtensions == m_client) {
        return;
    }
    m_readingExtensions = m_client;
    // A read that fails leaves the flag unset. The lookups then go on with the plain capabilities and probably fail with the same network error.
    m_client->detectCapabilities(this, [this, client = QPointer<SubsonicClient>(m_client)]() {
        if (m_readingExtensions == client) {
            m_readingExtensions = nullptr;
        }
        const auto waiting = std::exchange(m_waitingForExtensions, {});
        for (const auto &proceed : waiting) {
            proceed();
        }
    });
}

bool LyricsService::restartIfStale(const LyricsRequest &request, quint64 generation, QObject *context, const Callback &done)
{
    if (generation == m_generation) {
        return false;
    }
    if (context) {
        fetch(request, context, done);
    }
    return true;
}

void LyricsService::askServer(const LyricsRequest &request, quint64 generation, QObject *context, Callback done)
{
    if (!m_client || m_offline) {
        finish(request, generation, LyricsResult::failed(), context, done);
        return;
    }
    // The service is the context of the server call, so the cache keeps the result also when the caller is gone.
    auto handle = [this, request, generation, context = QPointer<QObject>(context), done = std::move(done)](bool failed, std::optional<Lyrics> lyrics) {
        if (restartIfStale(request, generation, context, done)) {
            return;
        }
        if (failed) {
            finish(request, generation, LyricsResult::failed(), context, done);
        } else if (lyrics) {
            finish(request, generation, LyricsResult::found(std::move(*lyrics)), context, done);
        } else if (m_lookupOnLrclib) {
            askLrclib(request, generation, context, done);
        } else {
            finish(request, generation, LyricsResult::notFound(), context, done);
        }
    };
    // The client pointer is checked again after the wait: the client or the generation can change while the extensions are read.
    whenExtensionsKnown([this, request, generation, handle]() {
        if (generation != m_generation || !m_client) {
            handle(true, std::nullopt);
            return;
        }
        if (m_client->capabilities().songLyrics) {
            m_client->getLyricsBySongId(request.songId, this, [handle](ApiResult<QList<StructuredLyrics>> result) {
                handle(!result.ok(), result.ok() ? chooseStructured(result.value()) : std::nullopt);
            });
        } else {
            m_client->getLyrics(request.artist, request.title, this, [handle](ApiResult<QString> result) {
                handle(!result.ok(), result.ok() ? fromText(result.value()) : std::nullopt);
            });
        }
    });
}

void LyricsService::askLrclib(const LyricsRequest &request, quint64 generation, QObject *context, Callback done)
{
    const LrclibClient::Query query{request.artist, request.title, request.album, request.durationMs};
    m_lrclib->get(query, this, [this, request, generation, context = QPointer<QObject>(context), done = std::move(done)](LrclibClient::Result result) {
        if (restartIfStale(request, generation, context, done)) {
            return;
        }
        switch (result.status) {
        case LrclibClient::Status::Found:
            finish(request, generation, LyricsResult::found(std::move(result.lyrics)), context, done);
            break;
        case LrclibClient::Status::NotFound:
            finish(request, generation, LyricsResult::notFound(), context, done);
            break;
        case LrclibClient::Status::Failed:
            finish(request, generation, LyricsResult::failed(), context, done);
            break;
        }
    });
}

void LyricsService::finish(const LyricsRequest &request, quint64 generation, LyricsResult result, QObject *context, const Callback &done)
{
    if (restartIfStale(request, generation, context, done)) {
        return;
    }
    if (result.status != LyricsResult::Status::Failed) {
        m_cache.insert(request.songId, result.value());
    }
    if (!context) {
        return;
    }
    QMetaObject::invokeMethod(
        context,
        [result = std::move(result), done]() {
            done(result);
        },
        Qt::QueuedConnection);
}
} // namespace Araeplay
