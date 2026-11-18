// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/presenceactivity.h"

#include <QJsonValue>

#include <algorithm>
#include <cmath>

namespace Araeplay
{
namespace
{
/// Unix seconds of a time in milliseconds. A time that is not a whole second goes to the second before it.
qint64 seconds(qint64 ms)
{
    return static_cast<qint64>(std::floor(static_cast<double>(ms) / 1000.0));
}

/// The longest key that the application sends. Discord documents no limit for an image key, but a key is short.
constexpr int kMaxImageKeyLength = 64;

/// An asset key has letters, digits, "_", "-", and "." only. Discord also accepts an address in this field (an external image), so any other
/// text, and especially an address, is not sent: the result is empty.
QString cleanKey(const QString &key)
{
    const QString trimmed = key.trimmed();
    const bool allowed = !trimmed.isEmpty() && trimmed.size() <= kMaxImageKeyLength
        && std::all_of(trimmed.cbegin(), trimmed.cend(), [](QChar character) {
               return (character.unicode() < 128 && character.isLetterOrNumber()) || character == QLatin1Char('_') || character == QLatin1Char('-')
                   || character == QLatin1Char('.');
           });
    return allowed ? trimmed : QString();
}
} // namespace

bool PresenceSettings::isValidApplicationId(const QString &id)
{
    if (id.size() < 15 || id.size() > 20) {
        return false;
    }
    return std::all_of(id.cbegin(), id.cend(), [](QChar character) {
        return character >= QLatin1Char('0') && character <= QLatin1Char('9');
    });
}

QJsonObject Activity::toJson() const
{
    QJsonObject object{{QStringLiteral("type"), kTypeListening}};
    if (statusText != PresenceStatusText::ApplicationName) {
        object.insert(QStringLiteral("status_display_type"), static_cast<int>(statusText));
    }
    if (!details.isEmpty()) {
        object.insert(QStringLiteral("details"), details);
    }
    if (!state.isEmpty()) {
        object.insert(QStringLiteral("state"), state);
    }
    if (start || end) {
        QJsonObject timestamps;
        if (start) {
            timestamps.insert(QStringLiteral("start"), *start);
        }
        if (end) {
            timestamps.insert(QStringLiteral("end"), *end);
        }
        object.insert(QStringLiteral("timestamps"), timestamps);
    }
    QJsonObject assets;
    if (!largeImage.isEmpty()) {
        assets.insert(QStringLiteral("large_image"), largeImage);
        if (!largeText.isEmpty()) {
            assets.insert(QStringLiteral("large_text"), largeText);
        }
    }
    if (!smallImage.isEmpty()) {
        assets.insert(QStringLiteral("small_image"), smallImage);
        if (!smallText.isEmpty()) {
            assets.insert(QStringLiteral("small_text"), smallText);
        }
    }
    if (!assets.isEmpty()) {
        object.insert(QStringLiteral("assets"), assets);
    }
    return object;
}

std::optional<Activity> buildActivity(const PresenceSettings &settings, const PresenceState &state, qint64 nowMs)
{
    if (state.kind == PresenceState::Kind::Stopped) {
        return std::nullopt;
    }
    const bool playing = state.kind == PresenceState::Kind::Playing;
    const PresenceTemplates &templates = playing ? settings.playing : settings.paused;
    const double speed = state.speed > 0.0 ? state.speed : 1.0;

    Activity activity;
    activity.statusText = settings.statusText;
    activity.details = renderField(templates.details, state.track, speed);
    activity.state = renderField(templates.state, state.track, speed);
    activity.largeImage = cleanKey(settings.largeImageKey);
    if (!activity.largeImage.isEmpty()) {
        activity.largeText = renderField(templates.largeImageText, state.track, speed);
    }
    if (!playing) {
        activity.smallImage = cleanKey(settings.smallImageKey);
        if (!activity.smallImage.isEmpty()) {
            activity.smallText = renderField(templates.smallImageText, state.track, speed);
        }
    }

    if (playing && settings.showTimer) {
        // The timer of Discord runs in real time. The position of the song runs "speed" times as fast.
        const qint64 position = std::max<qint64>(0, state.positionMs);
        const qint64 duration = state.track.durationMs;
        const bool hasEnd = duration > 0;
        const qint64 startMs = nowMs - static_cast<qint64>(std::llround(static_cast<double>(position) / speed));
        const qint64 endMs = nowMs + static_cast<qint64>(std::llround(static_cast<double>(std::max<qint64>(0, duration - position)) / speed));
        switch (settings.timer) {
        case PresenceTimer::Elapsed:
            activity.start = seconds(startMs);
            break;
        case PresenceTimer::Remaining:
            if (hasEnd) {
                activity.end = seconds(endMs);
            }
            break;
        case PresenceTimer::Bar:
            activity.start = seconds(startMs);
            if (hasEnd) {
                activity.end = seconds(endMs);
            }
            break;
        }
    }
    return activity;
}
} // namespace Araeplay
