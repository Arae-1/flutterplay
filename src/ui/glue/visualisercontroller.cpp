// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/visualisercontroller.h"

#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/theme/hct.h"

#include <KConfigGroup>
#include <KLocalizedString>

#include <algorithm>

namespace Araeplay
{
namespace
{
const QString kGroup = QStringLiteral("Visualiser");
const QString kEnabledKey = QStringLiteral("Enabled");
const QString kStyleKey = QStringLiteral("Style");
const QString kColourModeKey = QStringLiteral("ColourMode");
const QString kCustomColourKey = QStringLiteral("CustomColour");
const QString kGradientKey = QStringLiteral("Gradient");
const QString kSecondColourKey = QStringLiteral("SecondColour");

const QColor kDefaultCustomColour(0x3d, 0xae, 0xe9);
const QColor kDefaultSecondColour(0xf6, 0x74, 0x00);

/// The smallest contrast ratio of WCAG 2.x for graphics.
constexpr double kMinimumContrast = 3.0;
/// The longest step of the animation in seconds. A long pause (a stopped timer) does not make a jump.
constexpr double kLongestStepSeconds = 0.25;

/// A colour is stored as text ("#rrggbb"). A text that is not a colour gives the default.
QColor readColour(const KConfigGroup &group, const QString &key, const QColor &fallback)
{
    const QColor colour(group.readEntry(key, fallback.name(QColor::HexRgb)));
    return colour.isValid() ? colour : fallback;
}
} // namespace

VisualiserController::VisualiserController(MpvPlayer *player, PlaybackController *playback, KSharedConfig::Ptr config, QObject *parent)
    : QObject(parent)
    , m_player(player)
    , m_playback(playback)
    , m_config(std::move(config))
    , m_customColour(kDefaultCustomColour)
    , m_secondColour(kDefaultSecondColour)
{
    const KConfigGroup group(m_config, kGroup);
    m_enabled = group.readEntry(kEnabledKey, false);
    m_style = static_cast<VisualiserStyle>(std::clamp(group.readEntry(kStyleKey, 0), 0, kVisualiserStyleCount - 1));
    m_colourMode = std::clamp(group.readEntry(kColourModeKey, static_cast<int>(ThemeColour)), 0, static_cast<int>(CustomColour));
    m_customColour = readColour(group, kCustomColourKey, kDefaultCustomColour);
    m_gradient = group.readEntry(kGradientKey, false);
    m_secondColour = readColour(group, kSecondColourKey, kDefaultSecondColour);

    m_clock.start();
    m_timer.setInterval(kIntervalMs);
    m_timer.setTimerType(Qt::PreciseTimer);
    connect(&m_timer, &QTimer::timeout, this, &VisualiserController::tick);
    if (m_playback && m_playback->activePlayer()) {
        m_player = m_playback->activePlayer();
    }
    connect(m_player, &MpvPlayer::analysisReady, this, &VisualiserController::onAnalysis);
    connect(m_playback, &PlaybackController::playingChanged, this, &VisualiserController::refresh);
    connect(m_playback, &PlaybackController::activePlayerChanged, this, &VisualiserController::setPlayer);
    refresh();
}

void VisualiserController::setPlayer(MpvPlayer *player)
{
    if (!player || player == m_player) {
        return;
    }
    if (m_player) {
        disconnect(m_player, &MpvPlayer::analysisReady, this, &VisualiserController::onAnalysis);
        m_player->setAnalysisEnabled(false);
    }
    m_player = player;
    m_lastArrived.reset();
    connect(m_player, &MpvPlayer::analysisReady, this, &VisualiserController::onAnalysis);
    refresh();
}

void VisualiserController::store() const
{
    KConfigGroup group(m_config, kGroup);
    group.writeEntry(kEnabledKey, m_enabled);
    group.writeEntry(kStyleKey, static_cast<int>(m_style));
    group.writeEntry(kColourModeKey, m_colourMode);
    group.writeEntry(kCustomColourKey, m_customColour.name(QColor::HexRgb));
    group.writeEntry(kGradientKey, m_gradient);
    group.writeEntry(kSecondColourKey, m_secondColour.name(QColor::HexRgb));
    group.sync();
}

void VisualiserController::setEnabled(bool enabled)
{
    if (m_enabled == enabled) {
        return;
    }
    m_enabled = enabled;
    store();
    refresh();
    Q_EMIT changed();
}

void VisualiserController::setStyle(int style)
{
    if (style < 0 || style >= kVisualiserStyleCount || style == this->style()) {
        return;
    }
    m_style = static_cast<VisualiserStyle>(style);
    store();
    Q_EMIT changed();
    Q_EMIT frameChanged();
}

QString VisualiserController::styleName() const
{
    return styleNames().value(style());
}

QStringList VisualiserController::styleNames()
{
    // The order is the order of VisualiserStyle.
    return {i18nc("@item:inlistbox visualiser style", "Bars"), i18nc("@item:inlistbox visualiser style", "Waveform"), i18nc("@item:inlistbox visualiser style", "Mirrored bars")};
}

void VisualiserController::nextStyle()
{
    setStyle((style() + 1) % kVisualiserStyleCount);
}

void VisualiserController::setColourMode(int mode)
{
    mode = std::clamp(mode, 0, static_cast<int>(CustomColour));
    if (m_colourMode == mode) {
        return;
    }
    m_colourMode = mode;
    store();
    Q_EMIT changed();
}

void VisualiserController::setCustomColour(const QColor &colour)
{
    if (!colour.isValid() || m_customColour == colour) {
        return;
    }
    m_customColour = colour;
    store();
    Q_EMIT changed();
}

void VisualiserController::setGradient(bool gradient)
{
    if (m_gradient == gradient) {
        return;
    }
    m_gradient = gradient;
    store();
    Q_EMIT changed();
}

void VisualiserController::setSecondColour(const QColor &colour)
{
    if (!colour.isValid() || m_secondColour == colour) {
        return;
    }
    m_secondColour = colour;
    store();
    Q_EMIT changed();
}

void VisualiserController::setWatching(bool watching)
{
    if (m_watching == watching) {
        return;
    }
    m_watching = watching;
    refresh();
    Q_EMIT watchingChanged();
}

void VisualiserController::setReducedMotion(bool reduced)
{
    if (m_reducedMotion == reduced) {
        return;
    }
    m_reducedMotion = reduced;
    m_timer.setInterval(reduced ? kReducedIntervalMs : kIntervalMs);
    Q_EMIT reducedMotionChanged();
}

bool VisualiserController::filterActive() const
{
    return m_player->analysisEnabled();
}

QColor VisualiserController::readable(const QColor &colour, const QColor &background) const
{
    const QRgb adjusted = ColorScience::withContrast(colour.rgb(), background.rgb(), kMinimumContrast);
    QColor result(adjusted);
    result.setAlpha(colour.alpha());
    return result;
}

void VisualiserController::resetToDefaults()
{
    m_style = VisualiserStyle::Bars;
    m_colourMode = ThemeColour;
    m_customColour = kDefaultCustomColour;
    m_gradient = false;
    m_secondColour = kDefaultSecondColour;
    store();
    Q_EMIT changed();
    Q_EMIT frameChanged();
}

void VisualiserController::refresh()
{
    const bool measure = m_enabled && m_watching;
    m_player->setAnalysisEnabled(measure);
    const bool picture = !m_bars.isSilent() || !m_waveform.isSilent();
    if (!measure) {
        m_pending.clear();
        m_lastArrived.reset();
        m_timer.stop();
        if (picture) {
            m_bars.reset();
            m_waveform.reset();
            Q_EMIT frameChanged();
        }
        return;
    }
    const bool playing = m_playback->isPlaying();
    if (!playing) {
        m_pending.clear();
        m_lastArrived.reset();
    }
    if ((playing || picture) && !m_timer.isActive()) {
        m_lastTickMs = m_clock.elapsed();
        m_timer.start();
    }
}

void VisualiserController::onAnalysis(const AnalysisFrame &frame)
{
    // The player answers with the newest measurement. The same measurement can come twice.
    if (!m_enabled || !m_watching || m_lastArrived == frame) {
        return;
    }
    m_lastArrived = frame;
    m_pending.push_back({frame, m_clock.elapsed()});
}

void VisualiserController::tick()
{
    const qint64 now = m_clock.elapsed();
    const double seconds = std::clamp(static_cast<double>(now - m_lastTickMs) / 1000.0, 0.0, kLongestStepSeconds);
    m_lastTickMs = now;

    if (!m_playback->isPlaying()) {
        fall(seconds);
        return;
    }
    m_player->requestAnalysis();
    // Take the newest measurement that is old enough. The measurements before it are not shown, but the waveform keeps their extremes.
    std::optional<AnalysisFrame> ready;
    while (!m_pending.empty() && now - m_pending.front().arrivedMs >= kDisplayDelayMs) {
        ready = m_pending.front().frame;
        m_pending.pop_front();
    }
    if (ready) {
        applyFrame(*ready, seconds);
    }
}

void VisualiserController::fall(double seconds)
{
    m_bars.fall(seconds);
    m_waveform.pushSilence();
    Q_EMIT frameChanged();
    if (m_bars.isSilent() && m_waveform.isSilent()) {
        m_timer.stop();
    }
}

void VisualiserController::applyFrame(const AnalysisFrame &frame, double seconds)
{
    m_bars.update(frame, seconds);
    m_waveform.push(frame.minimum, frame.maximum);
    Q_EMIT frameChanged();
    // The picture must fall to zero when no more levels come, also when the call came from outside the timer.
    if (m_enabled && m_watching && !m_timer.isActive()) {
        m_lastTickMs = m_clock.elapsed();
        m_timer.start();
    }
}
} // namespace Araeplay
