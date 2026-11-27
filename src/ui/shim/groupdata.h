// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>
#include <QtGlobal>

namespace Flutterplay
{
enum class RepeatMode : quint8 {
    Off = 0,
    All = 1,
    One = 2,
};

/// The song data that the UI shows. The member does not look it up on the server.
struct SongInfo {
    QString songId;
    QString title;
    QString artist;
    QString album;
    /// The length of the song in milliseconds, as the server of the device that put the song in the queue gave it. 0 when it is not known.
    /// The seek bar shows this length. The length that the player finds in a stream is only an estimate when the server transcodes the song.
    qint64 durationMs = 0;

    bool operator==(const SongInfo &) const = default;
    /// True when the id is not empty and all fields are inside the limits.
    bool isValid() const;
};

struct Suggestion {
    quint64 suggestionId = 0;
    quint32 memberId = 0;
    QString memberName;
    SongInfo song;

    bool operator==(const Suggestion &) const = default;
};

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

namespace GroupGuest
{
Q_NAMESPACE

/// The reason why the connection ended.
enum class Error {
    None, ///< the owner closed the connection
    WrongKey,
    HostFull,
    Kicked,
    SessionEnded,
    ConnectionLost,
    HandshakeTimeout,
    VersionMismatch,
    /// The host runs the handshake of another guest.
    HostBusy,
    /// The host does not accept new members.
    JoinClosed,
    /// The host or the guest sent a message that does not fit to the handshake.
    HandshakeFailed,
    /// The guest cannot make a connection to the address: nobody listens there, the address is wrong, or a firewall blocks it.
    HostUnreachable,
};
Q_ENUM_NS(Error)
} // namespace GroupGuest
} // namespace Flutterplay
