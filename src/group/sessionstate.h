// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/shim/groupdata.h"
#include "ui/shim/groupmode.h"

#include <QList>
#include <QObject>
#include <QString>
#include <QtGlobal>

#include <optional>

namespace Araeplay
{
/// The limits of the session. The host and the codec both enforce them.
namespace SessionLimits
{
inline constexpr int maxQueueItems = 400;
inline constexpr int maxMembers = 9; ///< 8 guests and the host
inline constexpr int maxSuggestionsPerMember = 20;
inline constexpr int maxSuggestions = 100;
inline constexpr int maxSongIdChars = 64;
inline constexpr int maxTextChars = 200; ///< title, artist, album
inline constexpr int maxNameChars = 32;
inline constexpr int maxGroupNameUnits = 250; ///< the name of the group in UTF-16 units; the sanitizer also limits it to 250 bytes of UTF-8
inline constexpr int maxProbeSamples = 5; ///< songs in the server probe at the join
inline constexpr qint64 maxSongDurationMs = 100LL * 3600 * 1000; ///< the length of a song, in milliseconds
} // namespace SessionLimits

/// The window for conflicting transport commands of different members, in nanoseconds (DESIGN.md section 6.13).
inline constexpr qint64 transportDebounceNs = 500'000'000;

/// A song that the host sends in the probe at the join (DESIGN.md section 6.13). The member looks it up on its own server.
struct ProbeSample {
    QString songId;
    QString title;
    QString artist;

    bool operator==(const ProbeSample &) const = default;
};

struct QueueItem {
    quint64 itemId = 0;
    SongInfo song;
    QString addedBy; ///< name of the member that put the song in the queue

    bool operator==(const QueueItem &) const = default;
};

struct MemberInfo {
    quint32 memberId = 0;
    QString name;

    bool operator==(const MemberInfo &) const = default;
};

/// The id of the host in MemberInfo and as the sender of a command.
inline constexpr quint32 hostMemberId = 0;

/// The state that the host owns and the members mirror. A late joiner gets all of it in one snapshot.
struct GroupState {
    QString groupName; ///< the label of the group; the host sets it once, and it does not change
    GroupMode mode = GroupMode::Equal;
    quint64 version = 0;
    QList<QueueItem> queue;
    quint64 currentItemId = 0; ///< 0 when no item is current
    bool playing = false;
    qint64 positionNs = 0;
    bool shuffle = false;
    RepeatMode repeat = RepeatMode::Off;
    /// The item that follows the current item. The host chooses it before the current item ends, so that every device
    /// can load it ahead (gapless playback). 0 when nothing follows.
    quint64 upcomingItemId = 0;
    /// True when the host made the current item current because the previous item ended. False after any other change.
    /// A member whose player is about to end the previous item waits for its own end instead of a jump.
    bool advanced = false;
    QList<MemberInfo> members; ///< the host is the first entry
    QList<Suggestion> suggestions;

    bool operator==(const GroupState &) const = default;

    /// The index of an item or -1.
    qsizetype indexOf(quint64 itemId) const;
    const QueueItem *find(quint64 itemId) const;
    const MemberInfo *findMember(quint32 memberId) const;
    /// Insert after an item. The id 0 means the front. Return false when the item is not in the queue.
    bool insertAfter(quint64 afterItemId, const QueueItem &item);
    bool remove(quint64 itemId);
    /// Move an item after another item. The id 0 means the front. Return false when an item is not in the queue.
    bool moveAfter(quint64 itemId, quint64 afterItemId);
};

/// Make a display name: no control characters, at most `maxNameChars`. An empty result gives `fallback`.
QString sanitizeMemberName(const QString &name, const QString &fallback);
} // namespace Araeplay
