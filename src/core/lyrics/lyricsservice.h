// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/subsonicclient.h"
#include "core/lyrics/lrclibclient.h"
#include "core/lyrics/lyrics.h"

#include <QObject>

#include <QList>

#include <functional>
#include <optional>

namespace Araeplay
{
/// What the service needs to know about a song.
struct LyricsRequest {
    QString songId;
    QString artist;
    QString title;
    QString album;
    qint64 durationMs = 0;
};

/// The answer of a lookup. "Not found" and "failed" differ: a song that has no lyrics is a final answer (the service keeps it),
/// and a failed lookup (network error, time-out) may work next time.
struct LyricsResult {
    enum class Status {
        Found,
        NotFound, ///< The sources answered and have no lyrics for the song.
        Failed, ///< A source did not answer, or answered with an error.
    };

    Status status = Status::NotFound;
    Lyrics lyrics; ///< The lyrics when the status is Found.

    static LyricsResult found(Lyrics lyrics)
    {
        return {Status::Found, std::move(lyrics)};
    }
    static LyricsResult notFound()
    {
        return {Status::NotFound, {}};
    }
    static LyricsResult failed()
    {
        return {Status::Failed, {}};
    }
    bool isFound() const
    {
        return status == Status::Found;
    }
    /// The lyrics when they are found, else nothing.
    std::optional<Lyrics> value() const
    {
        return isFound() ? std::optional<Lyrics>(lyrics) : std::nullopt;
    }
};

/// Finds the lyrics of a song.
///
/// Order: (0) the local source, when there is one (the offline cache; see setLocalSource()). (1) the Navidrome server. The call getLyricsBySongId is used when the server has the extension "songLyrics",
/// else the older call getLyrics (artist and title). (2) Only when the server has no lyrics, and the setting is on:
/// lrclib.net. When the server fails (network or API error), the service does not ask lrclib.net.
///
/// The cache keeps the results by song id, also "no lyrics". A failure (network error, time-out) is not cached, so the
/// next request tries again. The cache is empty after the client or the setting changes.
/// Each lookup has the generation that was current when it started. The generation changes when the client or the setting changes.
/// A lookup that finishes in an older generation is not stored and not shown: the service starts it again in the current generation.
/// Before the first server lookup, the service reads the extensions of the server when the client has not done it yet.
/// The local source (the offline cache) answers before the server. It answers also when no server is set.
class LyricsService : public QObject
{
    Q_OBJECT

public:
    using Callback = std::function<void(LyricsResult)>;
    /// A source that is asked first. It gives its answer later, with the context. It gives no value when it has no record of the
    /// song: the service then asks the server. A value NotFound is a record: the service asks nothing more. The source shall not
    /// answer with the status Failed. The callback of the source may not run when the context is deleted.
    using LocalSource = std::function<void(const QString &songId, QObject *context, std::function<void(std::optional<LyricsResult>)> answer)>;

    /// The service uses the lrclib client. The service does not own it.
    explicit LyricsService(LrclibClient *lrclib, QObject *parent = nullptr);

    /// The client of the active server. Null when there is no server. The service does not own it.
    void setClient(SubsonicClient *client);
    bool lookupOnLrclib() const
    {
        return m_lookupOnLrclib;
    }
    /// Look up lyrics on lrclib.net when the server has none. Off by default.
    void setLookupOnLrclib(bool enabled);

    /// Set the local source, or an empty function for none.
    void setLocalSource(LocalSource source);

    /// In offline mode the service asks no server and not lrclib.net. A song that the cache and the local source do not have gives the
    /// result Failed, which is not cached.
    void setOffline(bool offline)
    {
        m_offline = offline;
    }

    LyricsCache &cache()
    {
        return m_cache;
    }

    /// Find the lyrics. The callback always runs later, not inside this call. It does not run when the context is deleted.
    void fetch(const LyricsRequest &request, QObject *context, Callback done);

private:
    void askServer(const LyricsRequest &request, quint64 generation, QObject *context, Callback done);
    void askLrclib(const LyricsRequest &request, quint64 generation, QObject *context, Callback done);
    /// Call "proceed" when the extensions of the server are known (or the read has ended).
    void whenExtensionsKnown(std::function<void()> proceed);
    /// True when the lookup is from an older generation. The service then starts it again, and the caller does not get the old result.
    bool restartIfStale(const LyricsRequest &request, quint64 generation, QObject *context, const Callback &done);
    /// Store a final result (not a failure) in the cache and give it to the caller.
    void finish(const LyricsRequest &request, quint64 generation, LyricsResult result, QObject *context, const Callback &done);

    LrclibClient *m_lrclib;
    SubsonicClient *m_client = nullptr;
    bool m_lookupOnLrclib = false;
    LocalSource m_localSource;
    bool m_offline = false;
    LyricsCache m_cache;
    quint64 m_generation = 0;
    SubsonicClient *m_readingExtensions = nullptr; ///< The client whose extensions are in a read.
    QList<std::function<void()>> m_waitingForExtensions;
};
} // namespace Araeplay
