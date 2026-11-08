// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupsessionhost.h"

#include "group/discoveryrecord.h"
#include "group/groupwire.h"

#include <QRandomGenerator>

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

GroupSessionHost::GroupSessionHost(Sender &sender, const Config &config, QObject *parent)
    : QObject(parent)
    , m_sender(sender)
    , m_clock(config.clock ? *config.clock : m_systemClock)
    , m_sampleSongs(config.sampleSongs)
{
    m_state.mode = config.mode;
    m_state.groupName = Discovery::sanitizeGroupName(config.groupName);
    m_state.members.append({hostMemberId, sanitizeMemberName(config.hostName, QStringLiteral("Host"))});
}

CommandResult GroupSessionHost::applyCommand(quint32 sender, const Command &command, QString *winnerName)
{
    if (winnerName) {
        winnerName->clear();
    }
    const MemberInfo *known = m_state.findMember(sender);
    if (!known) {
        return CommandResult::NotMember;
    }
    const MemberInfo who = *known;
    const bool fromHost = sender == hostMemberId;

    switch (command.kind) {
    case CommandKind::Resync:
        if (!fromHost) {
            sendSnapshot(sender);
        }
        return CommandResult::Ok;
    case CommandKind::Suggest:
        return suggest(who, command.song);
    case CommandKind::Withdraw:
        return withdraw(who, command.id);
    case CommandKind::SetMode:
    case CommandKind::Accept:
    case CommandKind::Reject:
        if (!fromHost) {
            return CommandResult::NotAllowed;
        }
        return command.kind == CommandKind::SetMode ? runMode(command)
                                                    : resolve(command.id, command.placement, command.kind == CommandKind::Accept);
    default:
        break;
    }

    // The other commands change the queue or the transport. In mode 2 only the host may do this.
    if (!fromHost && m_state.mode == GroupMode::HostControl) {
        return CommandResult::NotAllowed;
    }
    switch (command.kind) {
    case CommandKind::Add:
    case CommandKind::Remove:
    case CommandKind::Move:
    case CommandKind::Clear:
        return runQueue(who, command);
    default:
        break;
    }

    if (!isTransportCommand(command.kind)) {
        return runTransport(who, command);
    }
    const CommandResult conflict = checkConflict(who, command);
    if (conflict != CommandResult::Ok) {
        if (winnerName) {
            *winnerName = m_last.name;
        }
        return conflict;
    }
    const quint64 versionBefore = m_state.version;
    const CommandResult result = runTransport(who, command);
    if (result == CommandResult::Ok && m_state.version != versionBefore) {
        m_last = {who.memberId, command.kind, who.name, m_clock.nowNs(), true};
    }
    return result;
}

CommandResult GroupSessionHost::checkConflict(const MemberInfo &who, const Command &command) const
{
    const bool inWindow = m_last.valid && m_last.sender != who.memberId && m_clock.nowNs() - m_last.timeNs < transportDebounceNs;
    if (!inWindow) {
        return CommandResult::Ok;
    }
    switch (command.kind) {
    case CommandKind::Play:
        return CommandResult::Ok; // Playing wins.
    case CommandKind::Pause:
        if (!m_state.playing) {
            return CommandResult::Ok; // Nothing to change. runTransport() accepts it.
        }
        if (m_last.kind == CommandKind::Play) {
            return CommandResult::PlayWins;
        }
        break;
    case CommandKind::Seek:
        if (m_last.kind == CommandKind::Seek) {
            return CommandResult::SeekTaken;
        }
        break;
    default:
        break;
    }
    const bool stale = command.stateSeen && (command.seenItemId != m_state.currentItemId || command.seenPlaying != m_state.playing);
    return stale ? CommandResult::Stale : CommandResult::Ok;
}

CommandResult GroupSessionHost::runTransport(const MemberInfo &who, const Command &command)
{
    switch (command.kind) {
    case CommandKind::Play: {
        if (m_state.currentItemId == 0) {
            if (m_state.queue.isEmpty()) {
                return CommandResult::NothingToPlay;
            }
            start(m_state.queue.first().itemId);
        } else if (m_state.playing) {
            return CommandResult::Ok;
        } else {
            m_state.playing = true;
            Q_EMIT playingChanged(true);
        }
        publishPlayback();
        announce(who.memberId, NoticeAction::Resume);
        return CommandResult::Ok;
    }
    case CommandKind::Pause:
        if (m_state.currentItemId == 0) {
            return CommandResult::NothingToPlay;
        }
        if (m_state.playing) {
            m_state.playing = false;
            Q_EMIT playingChanged(false);
            publishPlayback();
            announce(who.memberId, NoticeAction::Pause);
        }
        return CommandResult::Ok;
    case CommandKind::Seek:
        if (command.positionNs < 0) {
            return CommandResult::Invalid;
        }
        if (m_state.currentItemId == 0) {
            return CommandResult::NothingToPlay;
        }
        m_state.positionNs = command.positionNs;
        Q_EMIT seekRequested(command.positionNs);
        publishPlayback();
        announce(who.memberId, NoticeAction::Seek);
        return CommandResult::Ok;
    case CommandKind::Next:
    case CommandKind::Previous: {
        const bool forward = command.kind == CommandKind::Next;
        const CommandResult result = skip(forward);
        if (result == CommandResult::Ok) {
            announce(who.memberId, forward ? NoticeAction::Next : NoticeAction::Previous);
        }
        return result;
    }
    case CommandKind::SetShuffle:
        m_state.shuffle = command.flag;
        publishPlayback();
        return CommandResult::Ok;
    case CommandKind::SetRepeat:
        m_state.repeat = command.repeat;
        publishPlayback();
        return CommandResult::Ok;
    case CommandKind::PlayItem:
        if (!m_state.find(command.id)) {
            return CommandResult::ItemGone;
        }
        start(command.id);
        publishPlayback();
        return CommandResult::Ok;
    default:
        return CommandResult::Invalid;
    }
}

CommandResult GroupSessionHost::runQueue(const MemberInfo &who, const Command &command)
{
    switch (command.kind) {
    case CommandKind::Add:
        return add(who, command);
    case CommandKind::Remove:
        return remove(command.id);
    case CommandKind::Move:
        return move(command);
    case CommandKind::Clear: {
        const bool wasEmpty = m_state.queue.isEmpty();
        const CommandResult result = clear();
        if (!wasEmpty) {
            announce(who.memberId, NoticeAction::Clear);
        }
        return result;
    }
    default:
        return CommandResult::Invalid;
    }
}

CommandResult GroupSessionHost::runMode(const Command &command)
{
    if (m_state.mode == command.mode) {
        return CommandResult::Ok;
    }
    m_state.mode = command.mode;
    ++m_state.version;
    sendToAll(type(MessageType::ModeChanged), SessionWire::encode(SessionMessages::ModeChanged{m_state.version, m_state.mode}));
    Q_EMIT modeChanged(m_state.mode);

    if (m_state.mode == GroupMode::Equal) {
        // The members clear their suggestion lists when they get the mode change. The open suggestions
        // join the end of the queue in order, as far as the queue has room.
        const QList<Suggestion> open = std::move(m_state.suggestions);
        m_state.suggestions.clear();
        for (const Suggestion &suggestion : open) {
            if (m_state.queue.size() >= SessionLimits::maxQueueItems) {
                break;
            }
            insertItem(m_state.queue.isEmpty() ? 0 : m_state.queue.last().itemId, suggestion.song, suggestion.memberName);
        }
        Q_EMIT suggestionsChanged();
    }
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::add(const MemberInfo &who, const Command &command)
{
    if (!command.song.isValid()) {
        return CommandResult::Invalid;
    }
    if (m_state.queue.size() >= SessionLimits::maxQueueItems) {
        return CommandResult::LimitReached;
    }
    quint64 after = 0;
    if (!resolvePlacement(command.placement, command.targetId, after)) {
        return CommandResult::ItemGone;
    }
    insertItem(after, command.song, who.name);
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::move(const Command &command)
{
    quint64 after = 0;
    if (!m_state.find(command.id) || !resolvePlacement(command.placement, command.targetId, after)) {
        return CommandResult::ItemGone;
    }
    if (after == command.id) {
        return CommandResult::Ok;
    }
    m_state.moveAfter(command.id, after);
    ++m_state.version;
    sendToAll(type(MessageType::QueueMove), SessionWire::encode(SessionMessages::QueueMove{m_state.version, command.id, after}));
    queueEdited();
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::remove(quint64 itemId)
{
    const qsizetype index = m_state.indexOf(itemId);
    if (index < 0) {
        return CommandResult::ItemGone;
    }
    const bool wasCurrent = itemId == m_state.currentItemId;
    const quint64 successor = wasCurrent && index + 1 < m_state.queue.size() ? m_state.queue.at(index + 1).itemId : 0;

    m_state.remove(itemId);
    ++m_state.version;
    sendToAll(type(MessageType::QueueRemove), SessionWire::encode(SessionMessages::QueueRemove{m_state.version, itemId}));
    Q_EMIT queueChanged();

    if (wasCurrent) {
        // The next item takes over and keeps the play state. Without a next item the playback stops.
        setCurrent(successor, m_state.playing && successor != 0);
        publishPlayback();
    } else if (refreshUpcoming()) {
        publishPlayback();
    }
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::clear()
{
    if (m_state.queue.isEmpty()) {
        return CommandResult::Ok;
    }
    m_state.queue.clear();
    ++m_state.version;
    sendToAll(type(MessageType::QueueClear), SessionWire::encode(SessionMessages::QueueClear{m_state.version}));
    setCurrent(0, false);
    m_state.upcomingItemId = 0;
    Q_EMIT queueChanged();
    Q_EMIT playbackChanged();
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::suggest(const MemberInfo &who, const SongInfo &song)
{
    if (who.memberId == hostMemberId) {
        return CommandResult::NotAllowed;
    }
    if (m_state.mode != GroupMode::HostControl) {
        return CommandResult::WrongMode;
    }
    if (!song.isValid()) {
        return CommandResult::Invalid;
    }
    qsizetype own = 0;
    for (const Suggestion &open : std::as_const(m_state.suggestions)) {
        own += open.memberId == who.memberId;
    }
    if (own >= SessionLimits::maxSuggestionsPerMember || m_state.suggestions.size() >= SessionLimits::maxSuggestions) {
        return CommandResult::LimitReached;
    }
    const Suggestion suggestion{m_nextSuggestionId++, who.memberId, who.name, song};
    m_state.suggestions.append(suggestion);
    ++m_state.version;
    sendToAll(type(MessageType::SuggestionAdded), SessionWire::encode(SessionMessages::SuggestionAdded{m_state.version, suggestion}));
    Q_EMIT suggestionsChanged();
    Q_EMIT suggestionAdded(suggestion);
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::withdraw(const MemberInfo &who, quint64 suggestionId)
{
    for (const Suggestion &suggestion : std::as_const(m_state.suggestions)) {
        if (suggestion.suggestionId == suggestionId) {
            if (suggestion.memberId != who.memberId) {
                return CommandResult::NotOwner;
            }
            removeSuggestion(suggestionId, SuggestionEnd::Withdrawn);
            return CommandResult::Ok;
        }
    }
    return CommandResult::SuggestionGone;
}

CommandResult GroupSessionHost::resolve(quint64 suggestionId, Placement placement, bool accept)
{
    const Suggestion *found = nullptr;
    for (const Suggestion &suggestion : std::as_const(m_state.suggestions)) {
        if (suggestion.suggestionId == suggestionId) {
            found = &suggestion;
        }
    }
    if (!found) {
        return CommandResult::SuggestionGone;
    }
    const Suggestion suggestion = *found;
    quint64 after = 0;
    if (accept) {
        if (placement != Placement::AfterCurrent && placement != Placement::End) {
            return CommandResult::Invalid;
        }
        if (m_state.queue.size() >= SessionLimits::maxQueueItems) {
            return CommandResult::LimitReached;
        }
        resolvePlacement(placement, 0, after);
    }
    removeSuggestion(suggestionId, accept ? SuggestionEnd::Accepted : SuggestionEnd::Rejected);
    if (accept) {
        insertItem(after, suggestion.song, suggestion.memberName);
    }
    return CommandResult::Ok;
}

CommandResult GroupSessionHost::skip(bool forward)
{
    if (m_state.queue.isEmpty()) {
        return CommandResult::NothingToPlay;
    }
    if (forward) {
        const quint64 target = nextItemId(m_state.repeat != RepeatMode::Off);
        if (target == 0) {
            stop();
        } else {
            start(target);
        }
    } else {
        const qsizetype index = m_state.indexOf(m_state.currentItemId);
        if (index < 0) {
            return CommandResult::NothingToPlay;
        }
        if (index > 0) {
            start(m_state.queue.at(index - 1).itemId);
        } else if (m_state.repeat == RepeatMode::All && m_state.queue.size() > 1) {
            start(m_state.queue.last().itemId);
        } else {
            start(m_state.currentItemId);
        }
    }
    publishPlayback();
    return CommandResult::Ok;
}

void GroupSessionHost::handleMessage(quint32 member, quint8 messageType, QByteArrayView payload)
{
    if (member == hostMemberId) {
        return;
    }
    if (messageType == type(MessageType::Hello)) {
        const auto hello = SessionWire::decodeHello(payload);
        if (!hello || m_state.findMember(member) || m_state.members.size() >= SessionLimits::maxMembers) {
            return;
        }
        const QString name = uniqueName(sanitizeMemberName(hello->name, QStringLiteral("Member")));
        m_state.members.append({member, name});
        ++m_state.version;
        sendSnapshot(member);
        sendProbe(member);
        publishMembers(member);
        Q_EMIT membersChanged();
        Q_EMIT memberJoined(name);
    } else if (messageType == type(MessageType::Command)) {
        if (const auto message = SessionWire::decodeCommand(payload)) {
            QString winnerName;
            const CommandResult result = applyCommand(member, message->command, &winnerName);
            m_sender.send(member, type(MessageType::CommandResult), SessionWire::encode(SessionMessages::Result{message->requestId, result, winnerName}));
        }
    }
}

void GroupSessionHost::memberDisconnected(quint32 member)
{
    const MemberInfo *known = member == hostMemberId ? nullptr : m_state.findMember(member);
    if (!known) {
        return;
    }
    const QString name = known->name;
    m_state.members.removeIf([member](const MemberInfo &info) {
        return info.memberId == member;
    });
    // The open suggestions of the member stay. They carry the name of the member.
    ++m_state.version;
    publishMembers(hostMemberId);
    Q_EMIT membersChanged();
    Q_EMIT memberLeft(name);
}

void GroupSessionHost::reportPosition(qint64 positionNs)
{
    m_state.positionNs = positionNs;
}

void GroupSessionHost::trackFinished()
{
    if (m_state.currentItemId == 0) {
        return;
    }
    // The members loaded the upcoming item ahead. The host starts exactly this item.
    refreshUpcoming();
    if (m_state.upcomingItemId != 0) {
        start(m_state.upcomingItemId, true);
    } else {
        stop();
    }
    publishPlayback();
}

bool GroupSessionHost::resolvePlacement(Placement placement, quint64 targetId, quint64 &afterItemId) const
{
    switch (placement) {
    case Placement::Front:
        afterItemId = 0;
        return true;
    case Placement::End:
        afterItemId = m_state.queue.isEmpty() ? 0 : m_state.queue.last().itemId;
        return true;
    case Placement::AfterCurrent:
        afterItemId = m_state.currentItemId;
        return true;
    case Placement::AfterItem:
        afterItemId = targetId;
        return m_state.find(targetId) != nullptr;
    }
    return false;
}

quint64 GroupSessionHost::nextItemId(bool wrap)
{
    const qsizetype size = m_state.queue.size();
    if (size == 0) {
        return 0;
    }
    const qsizetype current = m_state.indexOf(m_state.currentItemId);
    if (m_state.shuffle) {
        if (size == 1) {
            return wrap || current < 0 ? m_state.queue.first().itemId : 0;
        }
        // The pick stays until the item is used or removed, so that the members can load it ahead.
        if (m_state.indexOf(m_shufflePick) < 0 || m_shufflePick == m_state.currentItemId) {
            // Choose one of the other items.
            qsizetype pick = QRandomGenerator::global()->bounded(current < 0 ? size : size - 1);
            if (current >= 0 && pick >= current) {
                ++pick;
            }
            m_shufflePick = m_state.queue.at(pick).itemId;
        }
        return m_shufflePick;
    }
    if (current + 1 < size) {
        return m_state.queue.at(current + 1).itemId;
    }
    return wrap ? m_state.queue.first().itemId : 0;
}

bool GroupSessionHost::refreshUpcoming()
{
    quint64 upcoming = 0;
    if (m_state.indexOf(m_state.currentItemId) >= 0) {
        upcoming = m_state.repeat == RepeatMode::One ? m_state.currentItemId : nextItemId(m_state.repeat == RepeatMode::All);
    }
    if (upcoming == m_state.upcomingItemId) {
        return false;
    }
    m_state.upcomingItemId = upcoming;
    return true;
}

void GroupSessionHost::queueEdited()
{
    Q_EMIT queueChanged();
    if (refreshUpcoming()) {
        publishPlayback();
    }
}

void GroupSessionHost::setCurrent(quint64 itemId, bool playing, bool advanced)
{
    const bool wasPlaying = m_state.playing;
    m_state.currentItemId = itemId;
    m_state.advanced = advanced;
    m_state.positionNs = 0;
    m_state.playing = playing;
    Q_EMIT currentItemChanged(itemId);
    if (playing != wasPlaying) {
        Q_EMIT playingChanged(playing);
    }
}

void GroupSessionHost::start(quint64 itemId, bool advanced)
{
    setCurrent(itemId, true, advanced);
}

void GroupSessionHost::stop()
{
    const bool wasPlaying = m_state.playing;
    m_state.playing = false;
    m_state.positionNs = 0;
    if (wasPlaying) {
        Q_EMIT playingChanged(false);
    }
    Q_EMIT seekRequested(0);
}

void GroupSessionHost::insertItem(quint64 afterItemId, const SongInfo &song, const QString &addedBy)
{
    const QueueItem item{m_nextItemId++, song, addedBy};
    m_state.insertAfter(afterItemId, item);
    ++m_state.version;
    sendToAll(type(MessageType::QueueInsert), SessionWire::encode(SessionMessages::QueueInsert{m_state.version, afterItemId, item}));
    queueEdited();
}

void GroupSessionHost::removeSuggestion(quint64 suggestionId, SuggestionEnd end)
{
    m_state.suggestions.removeIf([suggestionId](const Suggestion &suggestion) {
        return suggestion.suggestionId == suggestionId;
    });
    ++m_state.version;
    sendToAll(type(MessageType::SuggestionRemoved), SessionWire::encode(SessionMessages::SuggestionRemoved{m_state.version, suggestionId, end}));
    Q_EMIT suggestionsChanged();
}

void GroupSessionHost::announce(quint32 sender, NoticeAction action)
{
    if (sender == hostMemberId || m_state.mode != GroupMode::Equal) {
        return;
    }
    const Notice message{m_state.findMember(sender)->name, action};
    // The sender knows what it did. The other members get the notice.
    sendToAll(type(MessageType::Notice), SessionWire::encode(message), sender);
    Q_EMIT notice(message);
}

void GroupSessionHost::publishPlayback()
{
    refreshUpcoming();
    ++m_state.version;
    const SessionMessages::Playback message{m_state.version, m_state.currentItemId, m_state.playing, m_state.positionNs,
                                            m_state.shuffle,  m_state.repeat,        m_state.upcomingItemId, m_state.advanced};
    sendToAll(type(MessageType::Playback), SessionWire::encode(message));
    Q_EMIT playbackChanged();
}

void GroupSessionHost::publishMembers(quint32 except)
{
    sendToAll(type(MessageType::Members), SessionWire::encode(SessionMessages::Members{m_state.version, m_state.members}), except);
}

void GroupSessionHost::sendSnapshot(quint32 member)
{
    m_sender.send(member, type(MessageType::Snapshot), SessionWire::encode(SessionMessages::Snapshot{m_state, member, m_state.findMember(member)->name}));
}

void GroupSessionHost::sendProbe(quint32 member)
{
    SessionMessages::Probe probe;
    const auto add = [&probe](const SongInfo &song) {
        const bool known = std::any_of(probe.samples.cbegin(), probe.samples.cend(), [&song](const ProbeSample &sample) {
            return sample.songId == song.songId;
        });
        if (!known && song.isValid() && probe.samples.size() < SessionLimits::maxProbeSamples) {
            probe.samples.append({song.songId, song.title, song.artist});
        }
    };
    for (const QueueItem &item : std::as_const(m_state.queue)) {
        add(item.song);
    }
    if (m_sampleSongs && probe.samples.size() < SessionLimits::maxProbeSamples) {
        for (const SongInfo &song : m_sampleSongs(SessionLimits::maxProbeSamples - int(probe.samples.size()))) {
            add(song);
        }
    }
    if (!probe.samples.isEmpty()) {
        m_sender.send(member, type(MessageType::Probe), SessionWire::encode(probe));
    }
}

void GroupSessionHost::sendToAll(quint8 messageType, const QByteArray &payload, quint32 except)
{
    for (const MemberInfo &member : std::as_const(m_state.members)) {
        if (member.memberId != hostMemberId && member.memberId != except) {
            m_sender.send(member.memberId, messageType, payload);
        }
    }
}

QString GroupSessionHost::uniqueName(const QString &wanted) const
{
    const auto taken = [this](const QString &name) {
        for (const MemberInfo &member : m_state.members) {
            if (member.name.compare(name, Qt::CaseInsensitive) == 0) {
                return true;
            }
        }
        return false;
    };
    QString name = wanted;
    for (int number = 2; taken(name); ++number) {
        name = QStringLiteral("%1 %2").arg(wanted).arg(number);
    }
    return name;
}
} // namespace Araeplay
