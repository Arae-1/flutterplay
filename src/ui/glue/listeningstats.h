// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/listeningstatsstore.h"

#include <QObject>
#include <QPointer>
#include <QVariantList>

#include <functional>

namespace Araeplay
{
class LibraryService;
class Session;

/// Exposes listening statistics from the local play history to QML.
///
/// The object follows the session: it loads statistics when the library opens, clears them when the server disconnects,
/// and reloads them when the library cache changes or when the period changes.
/// The session must outlive this object.
class ListeningStats : public QObject
{
    Q_OBJECT
    Q_PROPERTY(Period period READ period WRITE setPeriod NOTIFY periodChanged)
    Q_PROPERTY(int totalPlays READ totalPlays NOTIFY statsChanged)
    Q_PROPERTY(qint64 totalDurationMs READ totalDurationMs NOTIFY statsChanged)
    Q_PROPERTY(int uniqueSongs READ uniqueSongs NOTIFY statsChanged)
    Q_PROPERTY(int uniqueAlbums READ uniqueAlbums NOTIFY statsChanged)
    Q_PROPERTY(int uniqueArtists READ uniqueArtists NOTIFY statsChanged)
    Q_PROPERTY(QVariantList topArtists READ topArtists NOTIFY statsChanged)
    Q_PROPERTY(QVariantList topAlbums READ topAlbums NOTIFY statsChanged)
    Q_PROPERTY(QVariantList topSongs READ topSongs NOTIFY statsChanged)
    Q_PROPERTY(QVariantList dailyPlays READ dailyPlays NOTIFY statsChanged)
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    Q_PROPERTY(bool loaded READ isLoaded NOTIFY loadedChanged)

public:
    enum Period {
        AllTime,
        Last7Days,
        Last30Days,
        Last365Days,
    };
    Q_ENUM(Period)

    static constexpr int kDefaultTopLimit = 10;

    explicit ListeningStats(Session *session, QObject *parent = nullptr);
    /// Use a caller-supplied clock function returning milliseconds since epoch. Intended for tests.
    ListeningStats(Session *session, std::function<qint64()> clock, QObject *parent = nullptr);
    ~ListeningStats() override;

    Period period() const
    {
        return m_period;
    }
    void setPeriod(Period period);

    int totalPlays() const
    {
        return m_report.summary.totalPlays;
    }
    qint64 totalDurationMs() const
    {
        return m_report.summary.totalDurationMs;
    }
    int uniqueSongs() const
    {
        return m_report.summary.uniqueSongs;
    }
    int uniqueAlbums() const
    {
        return m_report.summary.uniqueAlbums;
    }
    int uniqueArtists() const
    {
        return m_report.summary.uniqueArtists;
    }
    QVariantList topArtists() const;
    QVariantList topAlbums() const;
    QVariantList topSongs() const;
    QVariantList dailyPlays() const;

    bool isLoading() const
    {
        return m_loading;
    }
    bool isLoaded() const
    {
        return m_loaded;
    }

    /// Reload statistics for the current period from the library cache.
    Q_INVOKABLE void refresh();

    /// Format total listening duration as a compact translated text.
    Q_INVOKABLE static QString formatListeningTime(qint64 durationMs);

Q_SIGNALS:
    void periodChanged();
    void statsChanged();
    void loadingChanged();
    void loadedChanged();

private:
    void bindLibrary();
    void applyReport(const ListeningStatsReport &report);
    void clearReport();
    void setLoading(bool loading);
    void setLoaded(bool loaded);

    Session *m_session;
    std::function<qint64()> m_clock;
    QPointer<LibraryService> m_library;
    Period m_period = AllTime;
    ListeningStatsReport m_report;
    bool m_loading = false;
    bool m_loaded = false;
    quint64 m_generation = 0;
};
} // namespace Araeplay
