// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/listeningstats.h"

#include "core/library/libraryservice.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QTime>

namespace Araeplay
{
namespace
{
template<typename T>
QVariantList toVariants(const QList<T> &items)
{
    QVariantList list;
    list.reserve(items.size());
    for (const T &item : items) {
        list.append(QVariant::fromValue(item));
    }
    return list;
}

/// Compute [sinceMs, untilMs] bounds for a period relative to nowMs.
QPair<qint64, qint64> boundsForPeriod(ListeningStats::Period period, qint64 nowMs)
{
    if (period == ListeningStats::AllTime) {
        return {0, 0};
    }
    int days = 7;
    if (period == ListeningStats::Last30Days) {
        days = 30;
    } else if (period == ListeningStats::Last365Days) {
        days = 365;
    }
    const QDate today = QDateTime::fromMSecsSinceEpoch(nowMs).date();
    const qint64 sinceMs = QDateTime(today.addDays(-(days - 1)), QTime(0, 0, 0)).toMSecsSinceEpoch();
    return {sinceMs, nowMs};
}
} // namespace

ListeningStats::ListeningStats(Session *session, QObject *parent)
    : ListeningStats(
          session,
          []() {
              return QDateTime::currentMSecsSinceEpoch();
          },
          parent)
{
}

ListeningStats::ListeningStats(Session *session, std::function<qint64()> clock, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_clock(std::move(clock))
{
    Q_ASSERT(m_session);
    connect(m_session, &Session::libraryChanged, this, &ListeningStats::bindLibrary);
    bindLibrary();
}

ListeningStats::~ListeningStats() = default;

void ListeningStats::setPeriod(Period period)
{
    if (m_period == period) {
        return;
    }
    m_period = period;
    Q_EMIT periodChanged();
    refresh();
}

QVariantList ListeningStats::topArtists() const
{
    return toVariants(m_report.topArtists);
}

QVariantList ListeningStats::topAlbums() const
{
    return toVariants(m_report.topAlbums);
}

QVariantList ListeningStats::topSongs() const
{
    return toVariants(m_report.topSongs);
}

QVariantList ListeningStats::dailyPlays() const
{
    return toVariants(m_report.dailyPlays);
}

void ListeningStats::bindLibrary()
{
    LibraryService *library = m_session->library();
    if (m_library != library) {
        if (m_library) {
            m_library->disconnect(this);
        }
        m_library = library;
        if (m_library) {
            connect(m_library, &LibraryService::libraryChanged, this, &ListeningStats::refresh);
        }
    }
    if (!m_library) {
        ++m_generation;
        clearReport();
        setLoading(false);
        setLoaded(false);
        return;
    }
    refresh();
}

void ListeningStats::refresh()
{
    const quint64 generation = ++m_generation;
    if (!m_library) {
        clearReport();
        setLoading(false);
        setLoaded(false);
        return;
    }
    setLoading(true);
    const auto [sinceMs, untilMs] = boundsForPeriod(m_period, m_clock());
    m_library->listeningStats(sinceMs, untilMs, kDefaultTopLimit, this, [this, generation](ListeningStatsReport report) {
        if (generation != m_generation) {
            return;
        }
        applyReport(report);
        setLoading(false);
        setLoaded(true);
    });
}

void ListeningStats::applyReport(const ListeningStatsReport &report)
{
    m_report = report;
    Q_EMIT statsChanged();
}

void ListeningStats::clearReport()
{
    m_report = {};
    Q_EMIT statsChanged();
}

void ListeningStats::setLoading(bool loading)
{
    if (m_loading != loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void ListeningStats::setLoaded(bool loaded)
{
    if (m_loaded != loaded) {
        m_loaded = loaded;
        Q_EMIT loadedChanged();
    }
}

QString ListeningStats::formatListeningTime(qint64 durationMs)
{
    const qint64 totalSeconds = qMax<qint64>(durationMs, 0) / 1000;
    if (totalSeconds == 0) {
        return i18nc("@info listening duration", "0 min");
    }
    if (totalSeconds < 60) {
        return i18nc("@info listening duration in seconds", "%1 s", totalSeconds);
    }
    const qint64 totalMinutes = totalSeconds / 60;
    const qint64 hours = totalMinutes / 60;
    const qint64 minutes = totalMinutes % 60;
    if (hours == 0) {
        return i18nc("@info listening duration in minutes", "%1 min", totalMinutes);
    }
    if (minutes == 0) {
        return i18nc("@info listening duration in hours", "%1 h", hours);
    }
    return i18nc("@info listening duration in hours and minutes", "%1 h %2 min", hours, minutes);
}
} // namespace Araeplay
