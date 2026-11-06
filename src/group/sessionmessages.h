// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionstate.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QString>

#include <optional>

namespace Araeplay
{
/// What a command did. The host sends it to the sender of the command.
enum class CommandResult : quint8 {
    Ok = 0,
    /// The mode or the role does not allow the command. In mode 2 a member can only suggest.
    NotAllowed = 1,
    /// The item is not in the queue any more.
    ItemGone = 2,
    SuggestionGone = 3,
    /// The suggestion belongs to another member.
    NotOwner = 4,
    /// The command has wrong fields.
    Invalid = 5,
    /// The queue or the suggestion list is full.
    LimitReached = 6,
    /// The queue is empty or no item is current.
    NothingToPlay = 7,
    /// A suggestion is only possible in mode 2.
    WrongMode = 8,
    /// The sender has not sent `hello`.
    NotMember = 9,
    /// The state changed since the member issued the command. The result names the member whose command won.
    Stale = 10,
    /// A pause came right after a play of another member. Playing wins. The result names that member.
    PlayWins = 11,
    /// A seek came right after a seek of another member. The first seek wins. The result names that member.
    SeekTaken = 12,
};

enum class CommandKind : quint8 {
    Play = 1, ///< resume, or start the first item
    Pause = 2,
    Seek = 3, ///< uses positionNs
    Next = 4,
    Previous = 5,
    SetShuffle = 6, ///< uses flag
    SetRepeat = 7, ///< uses repeat
    Add = 8, ///< uses song and placement (and targetId for AfterItem)
    Remove = 9, ///< uses id
    Move = 10, ///< uses id, placement (and targetId for AfterItem)
    Clear = 11,
    PlayItem = 12, ///< uses id
    Suggest = 13, ///< uses song
    Withdraw = 14, ///< uses id (suggestion)
    Accept = 15, ///< uses id (suggestion) and placement (AfterCurrent or End)
    Reject = 16, ///< uses id (suggestion)
    SetMode = 17, ///< uses mode
    Resync = 18, ///< the member asks for a new snapshot
};

/// True for the commands that the conflict rules of the host check: play, pause, seek, next, previous.
constexpr bool isTransportCommand(CommandKind kind)
{
    return kind == CommandKind::Play || kind == CommandKind::Pause || kind == CommandKind::Seek || kind == CommandKind::Next
        || kind == CommandKind::Previous;
}

/// Where a song goes in the queue.
enum class Placement : quint8 {
    Front = 0,
    End = 1,
    AfterCurrent = 2,
    AfterItem = 3, ///< after the item `targetId`
};

/// A command of a member or of the host UI. All items and suggestions are named by id, never by index.
struct Command {
    CommandKind kind = CommandKind::Play;
    quint64 id = 0;
    quint64 targetId = 0;
    Placement placement = Placement::End;
    qint64 positionNs = 0;
    bool flag = false;
    RepeatMode repeat = RepeatMode::Off;
    GroupMode mode = GroupMode::Equal;
    SongInfo song;
    /// The play state that the sender saw when it issued a transport command (play, pause, seek, next, previous).
    /// When `stateSeen` is false, the host does not check for a stale command. The member object sets the fields.
    bool stateSeen = false;
    quint64 seenItemId = 0;
    bool seenPlaying = false;
};

/// A member action that the other members see as a short notice.
enum class NoticeAction : quint8 {
    Next = 1,
    Previous = 2,
    Seek = 3,
    Pause = 4,
    Resume = 5,
    Clear = 6,
};

struct Notice {
    QString memberName;
    NoticeAction action = NoticeAction::Next;

    bool operator==(const Notice &) const = default;
};

/// How a suggestion ended.
enum class SuggestionEnd : quint8 {
    Accepted = 1,
    Rejected = 2,
    Withdrawn = 3,
};

/// The messages between the session objects. All messages with a `version` change the state by one step.
namespace SessionMessages
{
struct Hello {
    QString name;
};
struct CommandMessage {
    quint32 requestId = 0;
    Command command;
};
struct Snapshot {
    GroupState state;
    quint32 selfId = 0;
    QString selfName;
};
struct QueueInsert {
    quint64 version = 0;
    quint64 afterItemId = 0;
    QueueItem item;
};
struct QueueRemove {
    quint64 version = 0;
    quint64 itemId = 0;
};
struct QueueMove {
    quint64 version = 0;
    quint64 itemId = 0;
    quint64 afterItemId = 0;
};
struct QueueClear {
    quint64 version = 0;
};
struct Playback {
    quint64 version = 0;
    quint64 currentItemId = 0;
    bool playing = false;
    qint64 positionNs = 0;
    bool shuffle = false;
    RepeatMode repeat = RepeatMode::Off;
    quint64 upcomingItemId = 0;
    bool advanced = false;
};
struct ModeChanged {
    quint64 version = 0;
    GroupMode mode = GroupMode::Equal;
};
struct Members {
    quint64 version = 0;
    QList<MemberInfo> members;
};
struct SuggestionAdded {
    quint64 version = 0;
    Suggestion suggestion;
};
struct SuggestionRemoved {
    quint64 version = 0;
    quint64 suggestionId = 0;
    SuggestionEnd end = SuggestionEnd::Rejected;
};
/// The host sends up to `SessionLimits::maxProbeSamples` songs after the snapshot. The member checks them against its own server.
struct Probe {
    QList<ProbeSample> samples;
};
struct Result {
    quint32 requestId = 0;
    CommandResult result = CommandResult::Ok;
    /// The name of the member whose command won, for Stale, PlayWins, and SeekTaken. Empty otherwise.
    QString winnerName;
};
} // namespace SessionMessages

/// The type bytes and the encoding of the control messages. A payload is rejected when a field is out of range,
/// a text is too long, a list is too long, or bytes follow the last field.
namespace SessionWire
{
using namespace SessionMessages;

QByteArray encode(const Hello &message);
QByteArray encode(const CommandMessage &message);
QByteArray encode(const Snapshot &message);
QByteArray encode(const QueueInsert &message);
QByteArray encode(const QueueRemove &message);
QByteArray encode(const QueueMove &message);
QByteArray encode(const QueueClear &message);
QByteArray encode(const SessionMessages::Playback &message);
QByteArray encode(const ModeChanged &message);
QByteArray encode(const Members &message);
QByteArray encode(const SuggestionAdded &message);
QByteArray encode(const SuggestionRemoved &message);
QByteArray encode(const Notice &message);
QByteArray encode(const Probe &message);
QByteArray encode(const Result &message);

std::optional<Hello> decodeHello(QByteArrayView payload);
std::optional<CommandMessage> decodeCommand(QByteArrayView payload);
std::optional<Snapshot> decodeSnapshot(QByteArrayView payload);
std::optional<QueueInsert> decodeQueueInsert(QByteArrayView payload);
std::optional<QueueRemove> decodeQueueRemove(QByteArrayView payload);
std::optional<QueueMove> decodeQueueMove(QByteArrayView payload);
std::optional<QueueClear> decodeQueueClear(QByteArrayView payload);
std::optional<SessionMessages::Playback> decodePlayback(QByteArrayView payload);
std::optional<ModeChanged> decodeModeChanged(QByteArrayView payload);
std::optional<Members> decodeMembers(QByteArrayView payload);
std::optional<SuggestionAdded> decodeSuggestionAdded(QByteArrayView payload);
std::optional<SuggestionRemoved> decodeSuggestionRemoved(QByteArrayView payload);
std::optional<Notice> decodeNotice(QByteArrayView payload);
std::optional<Probe> decodeProbe(QByteArrayView payload);
std::optional<Result> decodeResult(QByteArrayView payload);
} // namespace SessionWire
} // namespace Araeplay
