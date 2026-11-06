// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionmessages.h"
#include "group/sessionstate.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QObject>

namespace Araeplay
{
/// The logic of a member for the queue, the modes, the suggestions, and the notices (DESIGN.md section 6.13).
///
/// The object mirrors the state of the host. It sends commands and suggestions, and it never changes the state
/// on its own. The host decides, and the update comes back. An update that does not fit to the version makes the
/// object ask the host for a new snapshot.
class GroupSessionMember : public QObject
{
    Q_OBJECT

public:
    /// How the object sends messages to the host.
    class Sender
    {
    public:
        virtual ~Sender() = default;
        /// Return false when the message was not sent.
        virtual bool send(quint8 type, const QByteArray &payload) = 0;
    };

    /// The sender must stay valid as long as this object exists. The name is the wish of the user.
    /// The host sends back the final name.
    GroupSessionMember(Sender &sender, const QString &wantedName, QObject *parent = nullptr);

    /// The state of the host as the member knows it. It is empty until joined() comes.
    const GroupState &state() const
    {
        return m_state;
    }
    bool isJoined() const
    {
        return m_joined;
    }
    /// The id and the name that the host assigned.
    quint32 selfId() const
    {
        return m_selfId;
    }
    QString selfName() const
    {
        return m_selfName;
    }

    /// Tell the host the wanted name. Call this when the transport is connected.
    void start();
    /// Handle a control message of the host. A message that does not decode is dropped.
    void handleMessage(quint8 type, QByteArrayView payload);

    /// Send a command to the host. A transport command gets the item and the play state that the member sees,
    /// unless the caller set them. The signal commandFinished() follows with the same request id.
    /// Return 0 when the message could not be sent.
    quint32 sendCommand(const Command &command);

Q_SIGNALS:
    /// The first snapshot arrived. The state is complete.
    void joined();
    /// The winner name is not empty when the result says that the command of another member won.
    void commandFinished(quint32 requestId, Araeplay::CommandResult result, const QString &winnerName);
    /// The state changed in the part that the name says.
    void queueChanged();
    void playbackChanged();
    void currentItemChanged(quint64 itemId);
    void modeChanged(Araeplay::GroupMode mode);
    void membersChanged();
    void suggestionsChanged();

    // Events for the UI.
    void notice(const Araeplay::Notice &notice);
    void memberJoined(const QString &name);
    void memberLeft(const QString &name);
    void suggestionAdded(const Araeplay::Suggestion &suggestion);
    /// A suggestion of this member was accepted or rejected.
    void suggestionResolved(const Araeplay::Suggestion &suggestion, Araeplay::SuggestionEnd end);
    /// An update did not fit to the state. The object asked for a new snapshot.
    void desynced();
    /// The host sent the probe songs after the join. The list is never empty.
    void probeReceived(const QList<Araeplay::ProbeSample> &samples);

private:
    void applySnapshot(const SessionMessages::Snapshot &snapshot);
    void applyMembers(const SessionMessages::Members &message);
    void applySuggestionRemoved(const SessionMessages::SuggestionRemoved &message);
    /// True when the update is the next one. Otherwise ask for a new snapshot.
    bool acceptVersion(quint64 version);
    void requestSnapshot();

    Sender &m_sender;
    QString m_wantedName;
    GroupState m_state;
    bool m_joined = false;
    bool m_waitingForSnapshot = false;
    quint32 m_selfId = 0;
    QString m_selfName;
    quint32 m_nextRequestId = 1;
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::ProbeSample)
