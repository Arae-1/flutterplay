// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/clock.h"
#include "group/sessionmessages.h"
#include "group/sessionstate.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QObject>

#include <functional>

namespace Araeplay
{
/// The logic of the host for the queue, the modes, the suggestions, and the notices (DESIGN.md section 6.13).
///
/// The object owns the state of the group. The host UI and the commands of the members both go through
/// applyCommand(). The host UI uses the sender `hostMemberId`. The object does not know the network and the player.
/// It sends bytes through `Sender`. It tells the player about changes with signals.
class GroupSessionHost : public QObject
{
    Q_OBJECT

public:
    /// How the object sends messages. The member ids are the ids of the transport.
    class Sender
    {
    public:
        virtual ~Sender() = default;
        virtual void send(quint32 member, quint8 type, const QByteArray &payload) = 0;
    };

    struct Config {
        GroupMode mode = GroupMode::Equal;
        QString hostName;
        /// The time source of the conflict window. Null means the system clock. The clock must stay valid
        /// as long as this object exists.
        const Clock *clock = nullptr;
        /// Gives up to `count` songs of the library for the server probe, when the queue has too few songs. Optional.
        std::function<QList<SongInfo>(int count)> sampleSongs;
        /// The label of the group. It is not the name of the host in the member list.
        QString groupName;
    };

    /// The sender must stay valid as long as this object exists.
    GroupSessionHost(Sender &sender, const Config &config, QObject *parent = nullptr);

    const GroupState &state() const
    {
        return m_state;
    }

    /// Run a command of the host or of a member. The host is the only authority. The order of the calls is the order
    /// of the execution. For the results Stale, PlayWins, and SeekTaken the name of the winner goes to `winnerName`.
    ///
    /// Conflict rules for the transport commands (DESIGN.md section 6.13): a command of another member than the sender of
    /// the last applied transport command, inside `transportDebounceNs` of that command, is dropped when it is
    /// stale, when it is a pause after a play, or when it is a seek after a seek. The same member is never checked.
    CommandResult applyCommand(quint32 sender, const Command &command, QString *winnerName = nullptr);

    /// Handle a control message of a member. A message that does not decode, a wrong type, and a message with the
    /// sender `hostMemberId` are dropped.
    void handleMessage(quint32 member, quint8 type, QByteArrayView payload);
    /// A member left or lost the connection. A member that sent no `hello` is not known and is ignored.
    void memberDisconnected(quint32 member);

    /// The player tells the host the position of the song. The position is part of the snapshot of a late joiner.
    /// It is not sent to the members. The clock sync does this.
    void reportPosition(qint64 positionNs);
    /// The player reached the end of the current song. The object starts the next song as the repeat mode says.
    void trackFinished();

Q_SIGNALS:
    /// The player shall load this item and start it at the position 0. The id 0 means that nothing is current.
    void currentItemChanged(quint64 itemId);
    void playingChanged(bool playing);
    void seekRequested(qint64 positionNs);
    /// The queue, the current item, the position, the shuffle flag, or the repeat mode changed.
    void queueChanged();
    void playbackChanged();
    void modeChanged(Araeplay::GroupMode mode);
    void membersChanged();
    void suggestionsChanged();

    // Events for the host UI.
    void notice(const Araeplay::Notice &notice);
    void memberJoined(const QString &name);
    void memberLeft(const QString &name);
    void suggestionAdded(const Araeplay::Suggestion &suggestion);

private:
    /// The last transport command that changed the state.
    struct LastTransport {
        quint32 sender = 0;
        CommandKind kind = CommandKind::Play;
        QString name;
        qint64 timeNs = 0;
        bool valid = false;
    };

    /// Decide if the conflict rules drop a transport command. Return Ok when the command may run.
    CommandResult checkConflict(const MemberInfo &who, const Command &command) const;
    CommandResult runTransport(const MemberInfo &who, const Command &command);
    CommandResult runQueue(const MemberInfo &who, const Command &command);
    CommandResult runMode(const Command &command);

    CommandResult add(const MemberInfo &who, const Command &command);
    CommandResult move(const Command &command);
    CommandResult remove(quint64 itemId);
    CommandResult clear();
    CommandResult suggest(const MemberInfo &who, const SongInfo &song);
    CommandResult withdraw(const MemberInfo &who, quint64 suggestionId);
    CommandResult resolve(quint64 suggestionId, Placement placement, bool accept);
    CommandResult skip(bool forward);

    /// Find the id of the item that a placement names. Return false when the target item is gone.
    bool resolvePlacement(Placement placement, quint64 targetId, quint64 &afterItemId) const;
    /// The item that follows the current item. With shuffle it is the stored pick (a new random item when there is none).
    quint64 nextItemId(bool wrap);
    /// Compute the upcoming item again. Return true when it changed.
    bool refreshUpcoming();
    /// A queue edit is done: tell the listeners, and publish the playback when the upcoming item changed.
    void queueEdited();
    /// Make an item current and set the play state. The position is 0.
    void setCurrent(quint64 itemId, bool playing, bool advanced = false);
    void start(quint64 itemId, bool advanced = false);
    void stop();
    void insertItem(quint64 afterItemId, const SongInfo &song, const QString &addedBy);
    void removeSuggestion(quint64 suggestionId, SuggestionEnd end);
    void announce(quint32 sender, NoticeAction action);
    void publishPlayback();
    void publishMembers(quint32 except);
    void sendSnapshot(quint32 member);
    /// Send the probe after the snapshot: songs of the queue first, then songs of `sampleSongs`. Send nothing without songs.
    void sendProbe(quint32 member);
    void sendToAll(quint8 type, const QByteArray &payload, quint32 except = hostMemberId);
    QString uniqueName(const QString &wanted) const;

    Sender &m_sender;
    GroupState m_state;
    quint64 m_nextItemId = 1;
    quint64 m_nextSuggestionId = 1;
    quint64 m_shufflePick = 0; ///< The random item that follows the current item in shuffle mode.
    SystemClock m_systemClock;
    const Clock &m_clock;
    LastTransport m_last;
    std::function<QList<SongInfo>(int)> m_sampleSongs;
};
} // namespace Araeplay
