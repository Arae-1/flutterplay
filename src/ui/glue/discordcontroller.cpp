// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/discordcontroller.h"

#include <KConfigGroup>

#include <algorithm>

namespace Araeplay
{
namespace
{
const QString kGroup = QStringLiteral("Discord");
const QString kEnabledKey = QStringLiteral("Enabled");
const QString kApplicationIdKey = QStringLiteral("ApplicationId");
const QString kLargeImageKey = QStringLiteral("LargeImageKey");
const QString kSmallImageKey = QStringLiteral("SmallImageKey");
const QString kPlayingDetailsKey = QStringLiteral("PlayingDetails");
const QString kPlayingStateKey = QStringLiteral("PlayingState");
const QString kPlayingLargeTextKey = QStringLiteral("PlayingLargeText");
const QString kPausedDetailsKey = QStringLiteral("PausedDetails");
const QString kPausedStateKey = QStringLiteral("PausedState");
const QString kPausedLargeTextKey = QStringLiteral("PausedLargeText");
const QString kPausedSmallTextKey = QStringLiteral("PausedSmallText");
const QString kShowTimerKey = QStringLiteral("ShowTimer");
const QString kTimerKey = QStringLiteral("Timer");
const QString kStatusDisplayKey = QStringLiteral("StatusDisplay");

PresenceSettings readSettings(const KConfigGroup &group)
{
    const PresenceSettings defaults;
    PresenceSettings s;
    s.applicationId = group.readEntry(kApplicationIdKey, defaults.applicationId).trimmed();
    // The switch cannot be on without a valid ID, also when the file says so.
    s.enabled = group.readEntry(kEnabledKey, false) && s.canEnable();
    s.largeImageKey = group.readEntry(kLargeImageKey, defaults.largeImageKey);
    s.smallImageKey = group.readEntry(kSmallImageKey, defaults.smallImageKey);
    s.playing.details = group.readEntry(kPlayingDetailsKey, defaults.playing.details);
    s.playing.state = group.readEntry(kPlayingStateKey, defaults.playing.state);
    s.playing.largeImageText = group.readEntry(kPlayingLargeTextKey, defaults.playing.largeImageText);
    s.paused.details = group.readEntry(kPausedDetailsKey, defaults.paused.details);
    s.paused.state = group.readEntry(kPausedStateKey, defaults.paused.state);
    s.paused.largeImageText = group.readEntry(kPausedLargeTextKey, defaults.paused.largeImageText);
    s.paused.smallImageText = group.readEntry(kPausedSmallTextKey, defaults.paused.smallImageText);
    s.showTimer = group.readEntry(kShowTimerKey, defaults.showTimer);
    s.timer = static_cast<PresenceTimer>(std::clamp(group.readEntry(kTimerKey, static_cast<int>(defaults.timer)), 0, static_cast<int>(PresenceTimer::Bar)));
    s.statusText = static_cast<PresenceStatusText>(
        std::clamp(group.readEntry(kStatusDisplayKey, static_cast<int>(defaults.statusText)), 0, static_cast<int>(PresenceStatusText::Details)));
    return s;
}

/// A song for the preview of a template.
TrackInfo sampleTrack()
{
    TrackInfo track;
    track.title = QStringLiteral("Midnight City");
    track.artist = QStringLiteral("M83");
    track.album = QStringLiteral("Hurry Up, We're Dreaming");
    track.genre = QStringLiteral("Electronic");
    track.year = 2011;
    track.trackNumber = 3;
    track.durationMs = 243'000;
    return track;
}
} // namespace

DiscordController::DiscordController(PlaybackController *playback, KSharedConfig::Ptr config, QObject *parent)
    : QObject(parent)
    , m_config(std::move(config))
    , m_observer(playback)
{
    connect(m_observer.client(), &DiscordClient::stateChanged, this, &DiscordController::connectionStateChanged);
    m_observer.setSettings(readSettings(KConfigGroup(m_config, kGroup)));
}

void DiscordController::apply(const PresenceSettings &settings)
{
    if (settings == m_observer.settings()) {
        return;
    }
    m_observer.setSettings(settings);
    store();
    Q_EMIT changed();
}

void DiscordController::store() const
{
    KConfigGroup group(m_config, kGroup);
    const PresenceSettings &s = m_observer.settings();
    group.writeEntry(kEnabledKey, s.enabled);
    group.writeEntry(kApplicationIdKey, s.applicationId);
    group.writeEntry(kLargeImageKey, s.largeImageKey);
    group.writeEntry(kSmallImageKey, s.smallImageKey);
    group.writeEntry(kPlayingDetailsKey, s.playing.details);
    group.writeEntry(kPlayingStateKey, s.playing.state);
    group.writeEntry(kPlayingLargeTextKey, s.playing.largeImageText);
    group.writeEntry(kPausedDetailsKey, s.paused.details);
    group.writeEntry(kPausedStateKey, s.paused.state);
    group.writeEntry(kPausedLargeTextKey, s.paused.largeImageText);
    group.writeEntry(kPausedSmallTextKey, s.paused.smallImageText);
    group.writeEntry(kShowTimerKey, s.showTimer);
    group.writeEntry(kTimerKey, static_cast<int>(s.timer));
    group.writeEntry(kStatusDisplayKey, static_cast<int>(s.statusText));
    m_config->sync();
}

void DiscordController::setEnabled(bool enabled)
{
    PresenceSettings s = settings();
    s.enabled = enabled && s.canEnable();
    apply(s);
}

void DiscordController::setApplicationId(const QString &id)
{
    PresenceSettings s = settings();
    s.applicationId = id.trimmed();
    s.enabled = s.enabled && s.canEnable();
    apply(s);
}

void DiscordController::setLargeImageKey(const QString &key)
{
    PresenceSettings s = settings();
    s.largeImageKey = key;
    apply(s);
}

void DiscordController::setSmallImageKey(const QString &key)
{
    PresenceSettings s = settings();
    s.smallImageKey = key;
    apply(s);
}

void DiscordController::setPlayingDetails(const QString &text)
{
    PresenceSettings s = settings();
    s.playing.details = text;
    apply(s);
}

void DiscordController::setPlayingState(const QString &text)
{
    PresenceSettings s = settings();
    s.playing.state = text;
    apply(s);
}

void DiscordController::setPlayingLargeText(const QString &text)
{
    PresenceSettings s = settings();
    s.playing.largeImageText = text;
    apply(s);
}

void DiscordController::setPausedDetails(const QString &text)
{
    PresenceSettings s = settings();
    s.paused.details = text;
    apply(s);
}

void DiscordController::setPausedState(const QString &text)
{
    PresenceSettings s = settings();
    s.paused.state = text;
    apply(s);
}

void DiscordController::setPausedLargeText(const QString &text)
{
    PresenceSettings s = settings();
    s.paused.largeImageText = text;
    apply(s);
}

void DiscordController::setPausedSmallText(const QString &text)
{
    PresenceSettings s = settings();
    s.paused.smallImageText = text;
    apply(s);
}

void DiscordController::setShowTimer(bool show)
{
    PresenceSettings s = settings();
    s.showTimer = show;
    apply(s);
}

void DiscordController::setTimer(int timer)
{
    PresenceSettings s = settings();
    s.timer = static_cast<PresenceTimer>(std::clamp(timer, 0, static_cast<int>(PresenceTimer::Bar)));
    apply(s);
}

void DiscordController::setStatusDisplay(int statusText)
{
    PresenceSettings s = settings();
    s.statusText = static_cast<PresenceStatusText>(std::clamp(statusText, 0, static_cast<int>(PresenceStatusText::Details)));
    apply(s);
}

QString DiscordController::preview(const QString &text) const
{
    return renderField(text, sampleTrack(), 1.0);
}

void DiscordController::resetToDefaults()
{
    PresenceSettings s;
    s.enabled = settings().enabled;
    s.applicationId = settings().applicationId;
    apply(s);
}

void DiscordController::shutdown()
{
    m_observer.shutdown();
}
} // namespace Araeplay
