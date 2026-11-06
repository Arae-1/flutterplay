// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupsessionmember.h"

#include "group/groupwire.h"

#include <algorithm>

namespace Araeplay
{
using GroupWire::MessageType;

namespace
{
constexpr quint8 type(MessageType messageType)
{
    return quint8(messageType);
}
} // namespace

GroupSessionMember::GroupSessionMember(Sender &sender, const QString &wantedName, QObject *parent)
    : QObject(parent)
    , m_sender(sender)
    , m_wantedName(sanitizeMemberName(wantedName, QStringLiteral("Member")))
{
}

void GroupSessionMember::start()
{
    m_sender.send(type(MessageType::Hello), SessionWire::encode(SessionMessages::Hello{m_wantedName}));
}

quint32 GroupSessionMember::sendCommand(const Command &command)
{
    Command sent = command;
    if (m_joined && !sent.stateSeen && isTransportCommand(sent.kind)) {
        sent.stateSeen = true;
        sent.seenItemId = m_state.currentItemId;
        sent.seenPlaying = m_state.playing;
    }
    const quint32 requestId = m_nextRequestId++;
    return m_sender.send(type(MessageType::Command), SessionWire::encode(SessionMessages::CommandMessage{requestId, sent})) ? requestId : 0;
}

void GroupSessionMember::handleMessage(quint8 messageType, QByteArrayView payload)
{
    using namespace SessionWire;
    switch (MessageType(messageType)) {
    case MessageType::Snapshot:
        if (const auto message = decodeSnapshot(payload)) {
            applySnapshot(*message);
        }
        return;
    case MessageType::CommandResult:
        if (const auto message = decodeResult(payload)) {
            Q_EMIT commandFinished(message->requestId, message->result, message->winnerName);
        }
        return;
    case MessageType::Probe:
        if (const auto message = decodeProbe(payload); message && m_joined && !message->samples.isEmpty()) {
            Q_EMIT probeReceived(message->samples);
        }
        return;
    case MessageType::Notice:
        if (const auto message = decodeNotice(payload); message && m_joined) {
            Q_EMIT notice(*message);
        }
        return;
    default:
        break;
    }

    // All other messages are updates. They need the snapshot and the next version.
    if (!m_joined) {
        return;
    }
    switch (MessageType(messageType)) {
    case MessageType::QueueInsert:
        if (const auto message = decodeQueueInsert(payload); message && acceptVersion(message->version)) {
            if (!m_state.insertAfter(message->afterItemId, message->item)) {
                return requestSnapshot();
            }
            Q_EMIT queueChanged();
        }
        return;
    case MessageType::QueueRemove:
        if (const auto message = decodeQueueRemove(payload); message && acceptVersion(message->version)) {
            if (!m_state.remove(message->itemId)) {
                return requestSnapshot();
            }
            Q_EMIT queueChanged();
        }
        return;
    case MessageType::QueueMove:
        if (const auto message = decodeQueueMove(payload); message && acceptVersion(message->version)) {
            if (!m_state.moveAfter(message->itemId, message->afterItemId)) {
                return requestSnapshot();
            }
            Q_EMIT queueChanged();
        }
        return;
    case MessageType::QueueClear:
        if (const auto message = decodeQueueClear(payload); message && acceptVersion(message->version)) {
            m_state.queue.clear();
            m_state.currentItemId = 0;
            m_state.upcomingItemId = 0;
            m_state.advanced = false;
            m_state.playing = false;
            m_state.positionNs = 0;
            Q_EMIT queueChanged();
            Q_EMIT currentItemChanged(0);
            Q_EMIT playbackChanged();
        }
        return;
    case MessageType::Playback:
        if (const auto message = decodePlayback(payload); message && acceptVersion(message->version)) {
            const bool itemChanged = m_state.currentItemId != message->currentItemId;
            m_state.currentItemId = message->currentItemId;
            m_state.playing = message->playing;
            m_state.positionNs = message->positionNs;
            m_state.shuffle = message->shuffle;
            m_state.repeat = message->repeat;
            m_state.upcomingItemId = message->upcomingItemId;
            m_state.advanced = message->advanced;
            if (itemChanged) {
                Q_EMIT currentItemChanged(m_state.currentItemId);
            }
            Q_EMIT playbackChanged();
        }
        return;
    case MessageType::ModeChanged:
        if (const auto message = decodeModeChanged(payload); message && acceptVersion(message->version)) {
            m_state.mode = message->mode;
            Q_EMIT modeChanged(m_state.mode);
            // The host moves the open suggestions to the queue when it switches to mode 1.
            if (m_state.mode == GroupMode::Equal && !m_state.suggestions.isEmpty()) {
                m_state.suggestions.clear();
                Q_EMIT suggestionsChanged();
            }
        }
        return;
    case MessageType::Members:
        if (const auto message = decodeMembers(payload); message && acceptVersion(message->version)) {
            applyMembers(*message);
        }
        return;
    case MessageType::SuggestionAdded:
        if (const auto message = decodeSuggestionAdded(payload); message && acceptVersion(message->version)) {
            m_state.suggestions.append(message->suggestion);
            Q_EMIT suggestionsChanged();
            Q_EMIT suggestionAdded(message->suggestion);
        }
        return;
    case MessageType::SuggestionRemoved:
        if (const auto message = decodeSuggestionRemoved(payload); message && acceptVersion(message->version)) {
            applySuggestionRemoved(*message);
        }
        return;
    default:
        return;
    }
}

void GroupSessionMember::applySnapshot(const SessionMessages::Snapshot &snapshot)
{
    const bool first = !m_joined;
    m_state = snapshot.state;
    m_selfId = snapshot.selfId;
    m_selfName = snapshot.selfName;
    m_joined = true;
    m_waitingForSnapshot = false;
    if (first) {
        Q_EMIT joined();
        return;
    }
    Q_EMIT modeChanged(m_state.mode);
    Q_EMIT queueChanged();
    Q_EMIT currentItemChanged(m_state.currentItemId);
    Q_EMIT playbackChanged();
    Q_EMIT membersChanged();
    Q_EMIT suggestionsChanged();
}

void GroupSessionMember::applyMembers(const SessionMessages::Members &message)
{
    const QList<MemberInfo> before = m_state.members;
    m_state.members = message.members;
    Q_EMIT membersChanged();
    for (const MemberInfo &member : message.members) {
        if (member.memberId != m_selfId && std::none_of(before.cbegin(), before.cend(), [&member](const MemberInfo &old) {
                return old.memberId == member.memberId;
            })) {
            Q_EMIT memberJoined(member.name);
        }
    }
    for (const MemberInfo &old : before) {
        if (!m_state.findMember(old.memberId)) {
            Q_EMIT memberLeft(old.name);
        }
    }
}

void GroupSessionMember::applySuggestionRemoved(const SessionMessages::SuggestionRemoved &message)
{
    const auto found = std::find_if(m_state.suggestions.cbegin(), m_state.suggestions.cend(), [&message](const Suggestion &suggestion) {
        return suggestion.suggestionId == message.suggestionId;
    });
    if (found == m_state.suggestions.cend()) {
        return requestSnapshot();
    }
    const Suggestion suggestion = *found;
    m_state.suggestions.erase(found);
    Q_EMIT suggestionsChanged();
    if (suggestion.memberId == m_selfId && message.end != SuggestionEnd::Withdrawn) {
        Q_EMIT suggestionResolved(suggestion, message.end);
    }
}

bool GroupSessionMember::acceptVersion(quint64 version)
{
    if (m_waitingForSnapshot) {
        return false;
    }
    if (version != m_state.version + 1) {
        requestSnapshot();
        return false;
    }
    m_state.version = version;
    return true;
}

void GroupSessionMember::requestSnapshot()
{
    if (m_waitingForSnapshot) {
        return;
    }
    m_waitingForSnapshot = true;
    Command command;
    command.kind = CommandKind::Resync;
    sendCommand(command);
    Q_EMIT desynced();
}
} // namespace Araeplay
