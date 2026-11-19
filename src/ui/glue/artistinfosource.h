// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/artistinfostore.h"
#include "ui/glue/session.h"

#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantList>

namespace Araeplay
{
/// What the page of an artist shows: the answer of the cache, and the similar artists that the library has (as Artist values).
struct ArtistInfoView {
    StoredArtistInfo stored;
    QVariantList similarArtists;
};

/// The information about one artist for the page of the artist: the biography, the links, and the similar artists (getArtistInfo2).
///
/// Navidrome may fetch this information from outside services (Last.fm and others). So the object asks the server only while "enabled" is
/// true. The page binds it to the setting "Show artist info", which is off by default. While "enabled" is false the object sends no
/// request, shows nothing, and does not read the cache.
///
/// The answer goes to the library cache (ArtistInfoStore), one row for each artist. The cache answers first. The object asks the server when
/// the cache has no answer for the artist, or when the answer is older than kLifetimeMs. A failed request keeps what the object shows.
/// Offline mode: no request. The object shows the cached answer, or nothing.
///
/// The similar artists are the artists of the server that the library cache holds, in the order of the server. An artist that the cache does
/// not hold is left out, so a tile always has a page. In offline mode only the artists that are ready offline are there (the rule of the
/// other artist lists). The texts are plain text: the parser removed the tags of the biography.
///
/// The session must outlive the object. The object follows a change of the server and of the offline mode.
class ArtistInfoSource : public QObject
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::Session *session READ session WRITE setSession NOTIFY sessionChanged)
    Q_PROPERTY(QString artistId READ artistId WRITE setArtistId NOTIFY artistIdChanged)
    /// The object asks the server and shows information only while this is true.
    Q_PROPERTY(bool enabled READ isEnabled WRITE setEnabled NOTIFY enabledChanged)
    Q_PROPERTY(QString biography READ biography NOTIFY infoChanged)
    /// The address of the artist on Last.fm, or empty.
    Q_PROPERTY(QString lastFmUrl READ lastFmUrl NOTIFY infoChanged)
    /// The address of the artist on MusicBrainz, or empty.
    Q_PROPERTY(QString musicBrainzUrl READ musicBrainzUrl NOTIFY infoChanged)
    /// Artist values of the similar artists that the library has.
    Q_PROPERTY(QVariantList similarArtists READ similarArtists NOTIFY infoChanged)
    /// True when there is something to show: a biography, a link, or a similar artist.
    Q_PROPERTY(bool hasInfo READ hasInfo NOTIFY infoChanged)
    /// True while a request to the server is on its way.
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)

public:
    /// The most similar artists that one request asks for.
    static constexpr int kSimilarCount = 20;
    /// The time for which an answer stays current: 7 days. The biography of an artist changes rarely.
    static constexpr qint64 kLifetimeMs = 7LL * 24 * 60 * 60 * 1000;

    explicit ArtistInfoSource(QObject *parent = nullptr);

    Session *session() const
    {
        return m_session;
    }
    void setSession(Session *session);
    QString artistId() const
    {
        return m_artistId;
    }
    void setArtistId(const QString &artistId);
    bool isEnabled() const
    {
        return m_enabled;
    }
    void setEnabled(bool enabled);

    QString biography() const
    {
        return m_biography;
    }
    QString lastFmUrl() const
    {
        return m_lastFmUrl;
    }
    QString musicBrainzUrl() const
    {
        return m_musicBrainzUrl;
    }
    QVariantList similarArtists() const
    {
        return m_similarArtists;
    }
    bool hasInfo() const
    {
        return !m_biography.isEmpty() || !m_lastFmUrl.isEmpty() || !m_musicBrainzUrl.isEmpty() || !m_similarArtists.isEmpty();
    }
    bool isLoading() const
    {
        return m_loading;
    }

Q_SIGNALS:
    void sessionChanged();
    void artistIdChanged();
    void enabledChanged();
    void infoChanged();
    void loadingChanged();

private:
    /// Read the cache and show it. Then ask the server when the cache has no current answer.
    void reload();
    /// Ask the server, unless the application is offline or the cached answer (made at "cachedAtMs", 0 for none) is current.
    void fetch(qint64 cachedAtMs);
    void show(const ArtistInfoView &view);
    void setLoading(bool loading);

    QPointer<Session> m_session;
    QString m_artistId;
    bool m_enabled = false;
    QString m_biography;
    QString m_lastFmUrl;
    QString m_musicBrainzUrl;
    QVariantList m_similarArtists;
    bool m_loading = false;
    int m_generation = 0; ///< Changes with each reload and each request. The answer of an older one is dropped.
};
} // namespace Araeplay
