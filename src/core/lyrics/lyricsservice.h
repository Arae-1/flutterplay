// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/subsonicclient.h"
#include "core/lyrics/lrclibclient.h"
#include "core/lyrics/lyrics.h"

#include <QObject>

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

/// Finds the lyrics of a song.
///
/// Order: (1) the Navidrome server. The call getLyricsBySongId is used when the server has the extension "songLyrics",
/// else the older call getLyrics (artist and title). (2) Only when the server has no lyrics, and the setting is on:
/// lrclib.net. When the server fails (network or API error), the service does not ask lrclib.net.
///
/// The cache keeps the results by song id, also "no lyrics". A failure (network error, time-out) is not cached, so the
/// next request tries again. The cache is empty after the client or the setting changes.
class LyricsService : public QObject
{
    Q_OBJECT

public:
    /// The result is empty when there are no lyrics, or when the lookup failed.
    using Callback = std::function<void(std::optional<Lyrics>)>;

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

    LyricsCache &cache()
    {
        return m_cache;
    }

    /// Find the lyrics. The callback always runs later, not inside this call. It does not run when the context is deleted.
    void fetch(const LyricsRequest &request, QObject *context, Callback done);

private:
    void askServer(const LyricsRequest &request, QObject *context, Callback done);
    void askLrclib(const LyricsRequest &request, QObject *context, Callback done);
    /// Store a final result in the cache and give it to the caller.
    void finish(const LyricsRequest &request, std::optional<Lyrics> lyrics, bool cacheable, QObject *context, const Callback &done);

    LrclibClient *m_lrclib;
    SubsonicClient *m_client = nullptr;
    bool m_lookupOnLrclib = false;
    LyricsCache m_cache;
};
} // namespace Araeplay
