// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/discord/presencetext.h"

#include <QJsonObject>
#include <QString>

#include <optional>

namespace Araeplay
{
/// The text templates of one playback state. A template uses the placeholders of expandTemplate(). An empty result means: the field is not sent.
struct PresenceTemplates {
    QString details;
    QString state;
    QString largeImageText;
    /// The text of the small image. Only the paused state shows a small image.
    QString smallImageText;

    friend bool operator==(const PresenceTemplates &, const PresenceTemplates &) = default;
};

/// What the timer of the activity shows while a song plays.
enum class PresenceTimer {
    Elapsed, ///< The time that the song has played, counting up.
    Remaining, ///< The time that is left, counting down.
    Bar, ///< Elapsed time, a bar, and the length of the song.
};

/// Which text of the activity Discord shows in the status of the user (the member list): "Listening to ..." with the name of the application,
/// the state line, or the details line.
enum class PresenceStatusText {
    ApplicationName = 0,
    State = 1,
    Details = 2,
};

struct PresenceSettings {
    bool enabled = false;
    /// The ID of the application in the developer portal of Discord. Empty by default. Nothing is sent without a valid ID.
    QString applicationId;
    /// The key of an image that the user uploaded in the "Art Assets" of that application. The application never sends an address.
    QString largeImageKey = QStringLiteral("araeplay");
    /// The key of the image that shows while the song is paused. Empty: no small image.
    QString smallImageKey;
    PresenceTemplates playing{QStringLiteral("{title}"), QStringLiteral("{artist}"), QStringLiteral("{album}"), QString()};
    PresenceTemplates paused{QStringLiteral("{title}"), QStringLiteral("Paused · {artist}"), QStringLiteral("{album}"), QStringLiteral("Paused")};
    bool showTimer = true;
    PresenceTimer timer = PresenceTimer::Elapsed;
    PresenceStatusText statusText = PresenceStatusText::ApplicationName;

    /// An application ID is a number of 15 to 20 digits (a snowflake).
    static bool isValidApplicationId(const QString &id);
    /// True when the ID is valid, so that the switch can go on.
    bool canEnable() const
    {
        return isValidApplicationId(applicationId);
    }

    friend bool operator==(const PresenceSettings &, const PresenceSettings &) = default;
};

/// The activity that the application sends to Discord ("Listening", type 2). It holds no address of any kind.
struct Activity {
    QString details;
    QString state;
    /// Unix time in seconds. Discord shows a timer when one of them is set, and a bar when both are set.
    std::optional<qint64> start;
    std::optional<qint64> end;
    QString largeImage;
    QString largeText;
    QString smallImage;
    QString smallText;
    PresenceStatusText statusText = PresenceStatusText::ApplicationName;

    /// The type "Listening" of the activity of Discord.
    static constexpr int kTypeListening = 2;

    QJsonObject toJson() const;
    friend bool operator==(const Activity &, const Activity &) = default;
};

/// What the playback does, as far as the activity needs to know.
struct PresenceState {
    enum class Kind { Stopped, Playing, Paused };
    Kind kind = Kind::Stopped;
    TrackInfo track;
    qint64 positionMs = 0;
    /// The factor by which the position moves in one second of real time.
    double speed = 1.0;
};

/// Make the activity for a state. Nothing for a stopped playback: the activity is cleared.
/// The paused state has no timestamps. The playing state has them when the timer is on: the start is the time when the position was 0,
/// and the end is the time when the position reaches the end of the song, both at the speed of the playback. "nowMs" is the Unix time in milliseconds.
std::optional<Activity> buildActivity(const PresenceSettings &settings, const PresenceState &state, qint64 nowMs);
} // namespace Araeplay
