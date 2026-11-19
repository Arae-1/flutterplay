// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/lyricscontroller.h"

#include "core/api/records.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "group/groupplayback.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <QCoreApplication>

namespace Araeplay
{
namespace
{
QString cssColor(const QColor &color)
{
    if (color.alpha() == 255) {
        return color.name(QColor::HexRgb);
    }
    return QStringLiteral("rgba(%1,%2,%3,%4)")
        .arg(color.red())
        .arg(color.green())
        .arg(color.blue())
        .arg(color.alphaF(), 0, 'f', 3);
}
} // namespace

int LyricsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_lines.size());
}

QVariant LyricsModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_lines.size()) {
        return {};
    }
    const LyricLine &line = m_lines.at(index.row());
    switch (role) {
    case TextRole:
        return line.text;
    case StartMsRole:
        return line.startMs;
    case CuesRole: {
        QVariantList list;
        list.reserve(line.cues.size());
        for (const LyricCue &cue : line.cues) {
            list.append(QVariantMap{{QStringLiteral("startMs"), cue.startMs}, {QStringLiteral("endMs"), cue.endMs}, {QStringLiteral("text"), cue.text}});
        }
        return list;
    }
    case HasCuesRole:
        return !line.cues.isEmpty();
    default:
        return {};
    }
}

QHash<int, QByteArray> LyricsModel::roleNames() const
{
    return {{TextRole, "text"}, {StartMsRole, "startMs"}, {CuesRole, "cues"}, {HasCuesRole, "hasCues"}};
}

void LyricsModel::setLines(const QList<LyricLine> &lines)
{
    beginResetModel();
    m_lines = lines;
    endResetModel();
}

LrclibClient::Options LyricsController::defaultLrclibOptions()
{
    LrclibClient::Options options;
    const QString version = QCoreApplication::applicationVersion();
    options.userAgent = version.isEmpty() ? QStringLiteral("araeplay") : QStringLiteral("araeplay/") + version;
    return options;
}

LyricsController::LyricsController(Session *session, Playback *playback, QObject *parent)
    : LyricsController(session, playback, defaultLrclibOptions(), parent)
{
}

LyricsController::LyricsController(Session *session, Playback *playback, const LrclibClient::Options &lrclibOptions, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_playback(playback)
    , m_lrclib(std::make_unique<LrclibClient>(lrclibOptions))
    , m_service(m_lrclib.get())
{
    PlaybackController *controller = m_playback->controller();
    connect(controller, &PlaybackController::currentSongInfoChanged, this, &LyricsController::refresh);
    connect(controller, &PlaybackController::positionChanged, this, &LyricsController::updatePosition);
    connect(m_playback->group(), &GroupPlayback::canControlChanged, this, &LyricsController::canSeekChanged);
    connect(m_session, &Session::libraryChanged, this, &LyricsController::bindServer);
    bindServer();
}

LyricsController::~LyricsController() = default;

void LyricsController::bindServer()
{
    m_service.setClient(m_session->subsonic());
    // The lyrics belong to the old server. Look up again when the module is on the screen.
    m_songId.clear();
    refresh();
}

void LyricsController::setActive(bool active)
{
    if (active == m_active) {
        return;
    }
    m_active = active;
    Q_EMIT activeChanged();
    if (m_active) {
        // A lookup that failed before is tried again. A lookup that worked comes from the cache.
        m_songId.clear();
        refresh();
    }
}

void LyricsController::setLookupOnLrclib(bool enabled)
{
    if (enabled == m_service.lookupOnLrclib()) {
        return;
    }
    m_service.setLookupOnLrclib(enabled);
    Q_EMIT lookupOnLrclibChanged();
    // The cache is empty now. The song that is on the screen gets a new lookup.
    m_songId.clear();
    refresh();
}

bool LyricsController::canSeek() const
{
    return m_playback->group()->canControl();
}

void LyricsController::seekToLine(int row)
{
    if (!m_synced || !canSeek() || row < 0 || row >= m_model.lines().size()) {
        return;
    }
    m_playback->controller()->seek(m_model.lines().at(row).startMs);
}

QString LyricsController::richTextForLine(int row, qint64 positionMs, const QColor &activeColor, const QColor &inactiveColor) const
{
    const QList<LyricLine> &lines = m_model.lines();
    if (row < 0 || row >= lines.size()) {
        return {};
    }
    const LyricLine &line = lines.at(row);
    if (line.cues.isEmpty()) {
        return line.text.toHtmlEscaped();
    }
    const QString activeCss = cssColor(activeColor);
    const QString inactiveCss = cssColor(inactiveColor);
    QString html;
    for (const LyricCue &cue : line.cues) {
        const QString &color = positionMs >= cue.startMs ? activeCss : inactiveCss;
        html += QStringLiteral("<span style=\"color:%1\">%2</span>").arg(color, cue.text.toHtmlEscaped());
    }
    return html;
}

void LyricsController::refresh()
{
    if (!m_active) {
        return;
    }
    const Song song = m_playback->controller()->queue()->currentSong();
    if (song.id == m_songId) {
        return;
    }
    m_songId = song.id;
    const quint64 token = ++m_token;
    if (song.id.isEmpty() || song.isRadio()) {
        setLoading(false);
        applyLyrics(std::nullopt);
        return;
    }
    // The old lines go at once, so the module never shows the lyrics of another song.
    applyLyrics(std::nullopt);
    setLoading(true);
    m_service.fetch({song.id, song.artistName, song.title, song.albumName, song.durationMs}, this, [this, token](LyricsResult result) {
        if (token != m_token) {
            return;
        }
        applyLyrics(result.value());
        setLoading(false);
    });
}

void LyricsController::setLoading(bool loading)
{
    if (loading != m_loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void LyricsController::applyLyrics(const std::optional<Lyrics> &lyrics)
{
    m_synced = lyrics && lyrics->synced;
    m_hasWordTiming = lyrics && lyrics->hasWordTiming();
    m_model.setLines(lyrics ? lyrics->lines : QList<LyricLine>());
    Q_EMIT linesChanged();
    updateCurrentIndex();
    setPositionMs((m_active && m_synced) ? m_playback->controller()->positionMs() : 0);
}

void LyricsController::updatePosition()
{
    updateCurrentIndex();
    if (m_active && m_synced) {
        setPositionMs(m_playback->controller()->positionMs());
    }
}

void LyricsController::updateCurrentIndex()
{
    const int index = m_synced ? currentLineIndex(m_model.lines(), m_playback->controller()->positionMs()) : -1;
    if (index != m_currentIndex) {
        m_currentIndex = index;
        Q_EMIT currentIndexChanged();
    }
}

void LyricsController::setPositionMs(qint64 positionMs)
{
    if (positionMs != m_positionMs) {
        m_positionMs = positionMs;
        Q_EMIT positionMsChanged();
    }
}
} // namespace Araeplay
