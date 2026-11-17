// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupplayback.h"

#include "group/groupadvertiser.h"
#include "group/groupbrowser.h"
#include "group/groupguesttransport.h"
#include "group/joinkey.h"
#include "group/grouphosttransport.h"
#include "group/sessiontransportlink.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/synctransportlink.h"

#include <QRandomGenerator>
#include <QScopedValueRollback>
#include <QSet>

#include <algorithm>
#include <chrono>

namespace Araeplay
{
namespace
{
QByteArray randomId()
{
    QByteArray id(16, Qt::Uninitialized);
    QRandomGenerator::system()->fillRange(reinterpret_cast<quint32 *>(id.data()), id.size() / int(sizeof(quint32)));
    return id;
}

RepeatMode fromQueueRepeat(PlayQueueModel::RepeatMode repeat)
{
    switch (repeat) {
    case PlayQueueModel::RepeatAll:
        return RepeatMode::All;
    case PlayQueueModel::RepeatOne:
        return RepeatMode::One;
    case PlayQueueModel::RepeatOff:
        break;
    }
    return RepeatMode::Off;
}

SongInfo toSongInfo(const Song &song)
{
    return {song.id, song.title, song.artistName, song.albumName, std::clamp<qint64>(song.durationMs, 0, SessionLimits::maxSongDurationMs)};
}

Song defaultSong(const SongInfo &info)
{
    Song song;
    song.id = info.songId;
    song.title = info.title;
    song.artistName = info.artist;
    song.albumName = info.album;
    song.durationMs = info.durationMs;
    // The group item has no cover art id. The server accepts the id of a song for getCoverArt, so the song id is the cover art id.
    song.coverArtId = info.songId;
    return song;
}

Command commandOf(CommandKind kind)
{
    Command command;
    command.kind = kind;
    return command;
}
} // namespace

/// The objects of a host. They live as long as the group.
struct GroupPlayback::HostRig : QObject {
    HostRig(const GroupHostTransport::Config &transportConfig, const GroupSessionHost::Config &sessionConfig, const Clock &clock,
            SyncPlayer &player, QObject *parent)
        : QObject(parent)
        , transport(transportConfig)
        , link(transport, sessionConfig)
        , syncHost(clock, player, SyncHost::Config{})
        , syncLink(syncHost, transport)
    {
    }

    GroupHostTransport transport;
    SessionHostLink link;
    SyncHost syncHost;
    SyncHostLink syncLink;
    std::unique_ptr<GroupAdvertiser> advertiser;
};

/// The objects of a member. They live as long as the connection.
struct GroupPlayback::MemberRig : QObject {
    MemberRig(const GroupGuestTransport::Config &transportConfig, const QString &name, const Clock &clock, SyncPlayer &player,
              std::function<void(const StateMessage &)> stateHandler, QObject *parent)
        : QObject(parent)
        , transport(transportConfig)
        , link(transport, name)
        , guest(clock, player, SyncGuest::Config{})
        , syncLink(guest, transport, std::move(stateHandler))
    {
    }

    GroupGuestTransport transport;
    SessionMemberLink link;
    SyncGuest guest;
    SyncGuestLink syncLink;
};

/// The transport delegate of the controller: the commands of the user become commands of the session.
class GroupPlayback::Delegate : public TransportDelegate
{
public:
    explicit Delegate(GroupPlayback &owner)
        : m_owner(owner)
    {
    }

    void play() override
    {
        m_owner.play();
    }
    void pause() override
    {
        m_owner.pause();
    }
    void next() override
    {
        m_owner.next();
    }
    void previous() override
    {
        m_owner.previous();
    }
    void seek(qint64 positionMs) override
    {
        m_owner.seek(positionMs);
    }
    void playIndex(int row) override
    {
        m_owner.playItem(m_owner.m_rowItems.value(row, 0));
    }
    void stop() override
    {
        m_owner.pause();
    }
    void playSongs(const QList<Song> &songs, int startRow) override
    {
        m_owner.playSongs(songs, startRow);
    }
    void setShuffle(bool shuffle) override
    {
        m_owner.setShuffle(shuffle);
    }
    void setRepeat(PlayQueueModel::RepeatMode repeat) override
    {
        m_owner.setRepeat(fromQueueRepeat(repeat));
    }

private:
    GroupPlayback &m_owner;
};

GroupPlayback::GroupPlayback(PlaybackController &controller, const Config &config, QObject *parent)
    : QObject(parent)
    , m_controller(controller)
    , m_queueOfPlayer(*controller.queue())
    , m_config(config)
    , m_clock(config.clock ? *config.clock : m_systemClock)
    , m_syncPlayer(controller)
    , m_delegate(std::make_unique<Delegate>(*this))
{
    if (!m_config.songResolver) {
        m_config.songResolver = defaultSong;
    }
    if (config.browserBackend) {
        m_browser = new GroupBrowser(config.browserBackend, this);
    }
    m_probeTimer.setSingleShot(true);
    m_probeTimer.setInterval(config.probeTimeoutMs);
    connect(&m_probeTimer, &QTimer::timeout, this, &GroupPlayback::finishProbe);
    m_reconnectTimer.setSingleShot(true);
    connect(&m_reconnectTimer, &QTimer::timeout, this, &GroupPlayback::connectMember);
    m_reconnectBudgetTimer.setSingleShot(true);
    m_reconnectBudgetTimer.setInterval(config.reconnectBudgetMs);
    connect(&m_reconnectBudgetTimer, &QTimer::timeout, this, [this] {
        leaveGroup();
        Q_EMIT sessionEnded(GroupGuestTransport::Error::ConnectionLost);
    });
    m_advanceTimer.setSingleShot(true);
    m_advanceTimer.setInterval(config.advanceTimeoutMs);
    connect(&m_advanceTimer, &QTimer::timeout, this, &GroupPlayback::advanceTimedOut);
    // The application can change the data of a queue entry later (it fills the ReplayGain values). The controller gets the new song.
    connect(&m_queueOfPlayer, &QAbstractItemModel::dataChanged, this, [this] {
        const int row = m_inGroup && m_upcomingGiven != 0 ? rowOf(m_upcomingGiven) : -1;
        if (row >= 0) {
            m_controller.setUpcoming(m_queueOfPlayer.songAt(row));
        }
    });
    connect(&m_controller, &PlaybackController::songFinished, this, &GroupPlayback::onSongFinished);
    connect(&m_controller, &PlaybackController::songFailed, this, &GroupPlayback::onSongFailed);
    connect(&m_controller, &PlaybackController::fileLoaded, this, [this] { m_hostFailures = 0; });
    connect(&m_controller, &PlaybackController::positionChanged, this, [this] {
        if (m_hostRig) {
            m_hostRig->link.session().reportPosition(m_controller.positionMs() * 1'000'000);
        }
    });
}

GroupPlayback::~GroupPlayback()
{
    if (m_inGroup || m_joining) {
        leave();
    }
}

// ---- Properties ----

const GroupState &GroupPlayback::state() const
{
    if (m_reconnecting) {
        return m_frozenState;
    }
    if (m_hostRig) {
        return m_hostRig->link.session().state();
    }
    if (m_memberRig && m_inGroup) {
        return m_memberRig->link.session().state();
    }
    return m_emptyState;
}

quint16 GroupPlayback::port() const
{
    return m_hostRig ? m_hostRig->transport.port() : 0;
}

quint32 GroupPlayback::selfId() const
{
    return m_memberRig ? m_memberRig->link.session().selfId() : hostMemberId;
}

GroupMode GroupPlayback::mode() const
{
    return state().mode;
}

bool GroupPlayback::canControl() const
{
    return m_role != Role::Member || state().mode == GroupMode::Equal;
}

QString GroupPlayback::groupName() const
{
    return state().groupName;
}

QString GroupPlayback::joinKey() const
{
    return m_hostRig ? m_hostRig->transport.joinKey() : QString();
}

bool GroupPlayback::shuffle() const
{
    return state().shuffle;
}

RepeatMode GroupPlayback::repeat() const
{
    return state().repeat;
}

void GroupPlayback::setMute(bool muted)
{
    if (m_muted != muted) {
        m_muted = muted;
        m_controller.setMuted(muted);
        Q_EMIT muteChanged();
    }
}

void GroupPlayback::setLatencyOffsetMs(int offsetMs)
{
    offsetMs = std::clamp(offsetMs, minLatencyOffsetMs(), maxLatencyOffsetMs());
    if (offsetMs == m_latencyOffsetMs) {
        return;
    }
    m_latencyOffsetMs = offsetMs;
    if (m_memberRig) {
        m_memberRig->guest.setLatencyOffsetNs(qint64(offsetMs) * 1'000'000);
    }
    Q_EMIT latencyOffsetMsChanged();
}

bool GroupPlayback::isValidJoinKey(const QString &text)
{
    return JoinKey::isValid(text);
}

int GroupPlayback::memberCount() const
{
    return int(state().members.size());
}

int GroupPlayback::suggestionCount() const
{
    return int(state().suggestions.size());
}

bool GroupPlayback::startBrowsing()
{
    return m_browser && m_browser->start();
}

void GroupPlayback::stopBrowsing()
{
    if (m_browser) {
        m_browser->stop();
    }
}

// ---- The life of the group ----

void GroupPlayback::setAvailable(bool available)
{
    if (m_available != available) {
        m_available = available;
        Q_EMIT availableChanged();
    }
}

bool GroupPlayback::host(const QString &groupName, const QString &displayName, GroupMode mode, quint16 port)
{
    if (m_role != Role::None || m_joining) {
        return false;
    }
    if (!m_available) {
        Q_EMIT unavailable();
        return false;
    }
    m_groupId = randomId();
    GroupHostTransport::Config transportConfig;
    transportConfig.hostId = randomId();
    transportConfig.groupId = m_groupId;
    transportConfig.liveness = m_config.liveness;
    GroupSessionHost::Config sessionConfig;
    sessionConfig.mode = mode;
    sessionConfig.hostName = displayName;
    sessionConfig.groupName = groupName;
    sessionConfig.sampleSongs = m_config.sampleSongs;
    auto *rig = new HostRig(transportConfig, sessionConfig, m_clock, m_syncPlayer, this);
    if (!rig->transport.listen(QHostAddress::Any, port)) {
        delete rig;
        return false;
    }
    if (m_config.publisher) {
        rig->advertiser = std::make_unique<GroupAdvertiser>(m_config.publisher, rig);
        rig->advertiser->start({m_groupId, groupName}, rig->transport.port());
    }
    if (m_browser) {
        m_browser->setOwnGroupId(m_groupId);
    }
    attachHostRig(rig);
    enterGroup(Role::Host);
    reconcile();
    return true;
}

template<typename Session>
void GroupPlayback::forwardEvents(Session &session)
{
    connect(&session, &Session::notice, this, &GroupPlayback::notice);
    connect(&session, &Session::memberJoined, this, &GroupPlayback::memberJoined);
    connect(&session, &Session::memberLeft, this, &GroupPlayback::memberLeft);
    connect(&session, &Session::suggestionAdded, this, &GroupPlayback::suggestionAdded);
}

void GroupPlayback::attachHostRig(HostRig *rig)
{
    m_hostRig = rig;
    GroupSessionHost &session = rig->link.session();
    forwardEvents(session);
    // The host runs the player in the slot of the signal, so that it sees the flags of the signals before.
    connect(&session, &GroupSessionHost::currentItemChanged, rig, [this, rig] {
        if (rig == m_hostRig) {
            m_hostRestart = true;
        }
    });
    connect(&session, &GroupSessionHost::seekRequested, rig, [this, rig](qint64 positionNs) {
        if (rig == m_hostRig) {
            m_hostSeek = positionNs;
        }
    });
    connect(&session, &GroupSessionHost::modeChanged, rig, [this, rig] {
        if (rig == m_hostRig) {
            reconcile();
        }
    });
    connect(&session, &GroupSessionHost::membersChanged, rig, [this, rig] {
        if (rig == m_hostRig && rig->advertiser) {
            rig->advertiser->setMemberCount(int(rig->link.session().state().members.size()));
        }
    });
    for (auto signal : {&GroupSessionHost::queueChanged, &GroupSessionHost::playbackChanged,
                        &GroupSessionHost::membersChanged, &GroupSessionHost::suggestionsChanged}) {
        connect(&session, signal, rig, [this, rig] {
            if (rig == m_hostRig) {
                reconcile();
            }
        });
    }
    connect(&rig->transport, &GroupHostTransport::joinKeyRotated, rig, [this, rig](const QString &key) {
        if (rig == m_hostRig) {
            Q_EMIT joinKeyChanged();
            Q_EMIT joinKeyRotated(key);
        }
    });
}

void GroupPlayback::join(const QString &address, quint16 port, const QString &key, const QString &name)
{
    if (m_role != Role::None || m_joining) {
        return;
    }
    if (!m_available) {
        Q_EMIT unavailable();
        return;
    }
    m_rejoin = {address, port, key, name, randomId()};
    m_joining = true;
    Q_EMIT joiningChanged();
    connectMember();
}

void GroupPlayback::connectMember()
{
    GroupGuestTransport::Config transportConfig;
    transportConfig.guestId = m_rejoin.guestId;
    transportConfig.liveness = m_config.liveness;
    auto *rig = new MemberRig(transportConfig, m_rejoin.name, m_clock, m_syncPlayer, [this](const StateMessage &state) { onSyncState(state); }, this);
    rig->guest.setLatencyOffsetNs(qint64(m_latencyOffsetMs) * 1'000'000);
    attachMemberRig(rig);
    rig->transport.connectToHost(m_rejoin.address, m_rejoin.port, m_rejoin.key);
}

void GroupPlayback::attachMemberRig(MemberRig *rig)
{
    m_memberRig = rig;
    GroupSessionMember &session = rig->link.session();
    forwardEvents(session);
    connect(&session, &GroupSessionMember::suggestionResolved, rig, [this](const Suggestion &suggestion, SuggestionEnd end) {
        Q_EMIT suggestionResolved(suggestion, end);
    });
    connect(&session, &GroupSessionMember::commandFinished, rig, [this, rig](quint32 requestId, CommandResult result, const QString &winner) {
        if (rig == m_memberRig) {
            handleResult(requestId, result, winner);
        }
    });
    connect(&session, &GroupSessionMember::probeReceived, rig, [this, rig](const QList<ProbeSample> &samples) {
        if (rig == m_memberRig) {
            startProbe(samples);
        }
    });
    connect(&rig->transport, &GroupGuestTransport::connected, rig, [rig] { rig->guest.start(); });
    connect(&session, &GroupSessionMember::joined, rig, [this, rig] {
        if (rig != m_memberRig) {
            return;
        }
        if (m_reconnecting) {
            endReconnect();
            return;
        }
        m_joining = false;
        Q_EMIT joiningChanged();
        enterGroup(Role::Member);
        reconcile();
    });
    connect(&session, &GroupSessionMember::modeChanged, rig, [this, rig] {
        if (rig == m_memberRig) {
            scheduleReconcile();
        }
    });
    for (auto signal : {&GroupSessionMember::queueChanged, &GroupSessionMember::playbackChanged,
                        &GroupSessionMember::membersChanged, &GroupSessionMember::suggestionsChanged}) {
        connect(&session, signal, rig, [this, rig] {
            if (rig == m_memberRig) {
                scheduleReconcile();
            }
        });
    }
    connect(&rig->transport, &GroupGuestTransport::disconnected, rig, [this, rig](GroupGuestTransport::Error reason) {
        if (rig != m_memberRig) {
            return;
        }
        if (!m_inGroup) {
            failJoin(reason);
        } else if (!canReconnectAfter(reason)) {
            leaveGroup();
            Q_EMIT sessionEnded(reason);
        } else {
            if (!m_reconnecting) {
                beginReconnect();
            }
            dropRigs();
            scheduleReconnect();
        }
    });
}

bool GroupPlayback::canReconnectAfter(GroupGuestTransport::Error reason)
{
    using Error = GroupGuestTransport::Error;
    // After every other reason the host or the key has said no: the host ended the group or removed the member, changed the key, or
    // closed the join window. A new try would not change this.
    return reason == Error::ConnectionLost || reason == Error::HostUnreachable || reason == Error::HandshakeTimeout || reason == Error::HostBusy
        || reason == Error::HostFull;
}

void GroupPlayback::beginReconnect()
{
    // The player stops to follow the host. The queue stays as it was, and the host sets the position again after the join.
    m_memberRig->guest.stop();
    m_frozenState = state();
    m_reconnecting = true;
    m_reconnectTries = 0;
    m_advanceTimer.stop();
    m_pendingSync.reset();
    m_controller.localPause();
    m_reconnectBudgetTimer.start();
    Q_EMIT reconnectingChanged();
}

void GroupPlayback::scheduleReconnect()
{
    const qint64 delay = qint64(m_config.reconnectFirstDelayMs) << qMin(m_reconnectTries, 20);
    ++m_reconnectTries;
    m_reconnectTimer.start(int(qMin<qint64>(delay, m_config.reconnectMaxDelayMs)));
}

void GroupPlayback::endReconnect()
{
    m_reconnecting = false;
    m_reconnectTimer.stop();
    m_reconnectBudgetTimer.stop();
    m_frozenState = {};
    Q_EMIT reconnectingChanged();
    Q_EMIT reconnected();
    reconcile();
}

void GroupPlayback::failJoin(GroupGuestTransport::Error reason)
{
    dropRigs();
    m_rejoin = {};
    m_joining = false;
    Q_EMIT joiningChanged();
    Q_EMIT joinFailed(reason);
}

void GroupPlayback::enterGroup(Role role)
{
    // The own queue waits aside. The player pauses, and the queue of the group replaces the queue.
    m_own.songs = m_queueOfPlayer.songs();
    m_own.row = m_queueOfPlayer.currentIndex();
    m_own.positionMs = m_controller.positionMs();
    m_own.shuffle = m_queueOfPlayer.shuffle();
    m_own.repeat = m_queueOfPlayer.repeat();
    m_controller.localPause();
    m_controller.setTransportDelegate(m_delegate.get());
    m_controller.setExternalSequencing(true);
    m_controller.localStop();
    m_queueOfPlayer.clear();
    m_rowItems.clear();
    m_upcomingGiven = 0;
    m_followItem = 0;
    m_pendingSync.reset();
    m_hostRestart = false;
    m_hostSeek.reset();
    m_hostHasTrack = false;
    m_hostPlaying = false;
    m_hostFailures = 0;
    m_inGroup = true;
    m_role = role;
    Q_EMIT roleChanged();
    Q_EMIT inGroupChanged();
    Q_EMIT joinKeyChanged();
}

void GroupPlayback::leave()
{
    if (m_inGroup) {
        leaveGroup();
    } else if (m_joining) {
        dropRigs();
        m_rejoin = {};
        m_joining = false;
        Q_EMIT joiningChanged();
    }
}

void GroupPlayback::leaveGroup()
{
    dropRigs();
    m_rejoin = {};
    m_reconnectTimer.stop();
    m_reconnectBudgetTimer.stop();
    m_frozenState = {};
    const bool wasReconnecting = std::exchange(m_reconnecting, false);
    m_advanceTimer.stop();
    m_advanceExpired = false;
    m_aheadItem = 0;
    m_controller.localStop();
    m_controller.setTransportDelegate(nullptr);
    m_controller.setExternalSequencing(false);
    setMute(false);
    m_controller.restore(m_own.songs, m_own.row, m_own.positionMs);
    m_own = {};
    m_rowItems.clear();
    m_pendingSync.reset();
    m_playRequest = 0;
    m_inGroup = false;
    m_role = Role::None;
    refreshModels();
    Q_EMIT roleChanged();
    Q_EMIT inGroupChanged();
    Q_EMIT joinKeyChanged();
    if (wasReconnecting) {
        Q_EMIT reconnectingChanged();
    }
}

void GroupPlayback::startProbe(const QList<ProbeSample> &samples)
{
    if (!m_config.checkSong || samples.isEmpty()) {
        return;
    }
    cancelProbe();
    m_probe = {m_probe.serial + 1, int(samples.size()), 0, 0, true};
    m_probeTimer.start();
    const quint64 serial = m_probe.serial;
    for (const ProbeSample &sample : samples) {
        // The check may call "done" at once, so the loop must not use the state after the call.
        m_config.checkSong(sample.songId, sample.title, sample.artist, [self = QPointer<GroupPlayback>(this), serial](SongCheck check) {
            if (!self || !self->m_probe.running || self->m_probe.serial != serial) {
                return;
            }
            --self->m_probe.pending;
            if (check != SongCheck::Unknown) {
                ++self->m_probe.checked;
                self->m_probe.matched += check == SongCheck::Match ? 1 : 0;
            }
            if (self->m_probe.pending == 0) {
                self->finishProbe();
            }
        });
        if (!m_probe.running) {
            return;
        }
    }
}

void GroupPlayback::finishProbe()
{
    if (!m_probe.running) {
        return;
    }
    const int matched = m_probe.matched;
    const int checked = m_probe.checked;
    cancelProbe();
    setOtherServerSuspected(suggestsOtherServer(matched, checked));
    Q_EMIT serverProbeFinished(matched, checked);
}

void GroupPlayback::setOtherServerSuspected(bool suspected)
{
    if (m_otherServerSuspected != suspected) {
        m_otherServerSuspected = suspected;
        Q_EMIT otherServerSuspectedChanged();
    }
}

void GroupPlayback::cancelProbe()
{
    m_probe.running = false;
    m_probeTimer.stop();
}

void GroupPlayback::dropRigs()
{
    cancelProbe();
    setOtherServerSuspected(false);
    // The rig stays alive for a short time after the close, so that the close frames reach the members.
    const auto release = [](QObject *rig) {
        QTimer::singleShot(std::chrono::seconds(2), rig, &QObject::deleteLater);
    };
    if (HostRig *rig = std::exchange(m_hostRig, nullptr)) {
        rig->link.session().disconnect(this);
        rig->advertiser.reset();
        rig->transport.close();
        release(rig);
    }
    if (MemberRig *rig = std::exchange(m_memberRig, nullptr)) {
        rig->link.session().disconnect(this);
        rig->transport.disconnectFromHost();
        release(rig);
    }
}

void GroupPlayback::setMode(GroupMode mode)
{
    Command command = commandOf(CommandKind::SetMode);
    command.mode = mode;
    submit(command);
}

void GroupPlayback::kick(quint32 memberId)
{
    if (m_hostRig && memberId != hostMemberId) {
        m_hostRig->transport.kick(memberId);
    }
}

// ---- Commands ----

bool GroupPlayback::allowed(const Command &command) const
{
    if (m_role != Role::Member || state().mode == GroupMode::Equal) {
        return true;
    }
    return command.kind == CommandKind::Suggest || command.kind == CommandKind::Withdraw;
}

CommandResult GroupPlayback::submit(const Command &command, quint32 *requestId)
{
    if (m_hostRig) {
        QString winner;
        const CommandResult result = m_hostRig->link.session().applyCommand(hostMemberId, command, &winner);
        if (result != CommandResult::Ok) {
            Q_EMIT commandRefused(result, winner);
        }
        return result;
    }
    if (!m_memberRig || !m_inGroup || m_reconnecting) {
        return CommandResult::NotMember;
    }
    if (!allowed(command)) {
        Q_EMIT commandRefused(CommandResult::NotAllowed, QString());
        return CommandResult::NotAllowed;
    }
    const quint32 id = m_memberRig->link.session().sendCommand(command);
    if (requestId) {
        *requestId = id;
    }
    return id != 0 ? CommandResult::Ok : CommandResult::NotMember;
}

void GroupPlayback::handleResult(quint32 requestId, CommandResult result, const QString &winnerName)
{
    if (result != CommandResult::Ok) {
        Q_EMIT commandRefused(result, winnerName);
    }
    if (requestId == m_playRequest && m_playRequest != 0) {
        m_playRequest = 0;
        const GroupState &current = state();
        if (result == CommandResult::Ok && m_playRow >= 0 && m_playRow < current.queue.size()) {
            playItem(current.queue.at(m_playRow).itemId);
        }
    }
}

void GroupPlayback::add(const Song &song, Placement placement)
{
    Command command = commandOf(CommandKind::Add);
    command.song = toSongInfo(song);
    command.placement = placement;
    submit(command);
}

void GroupPlayback::remove(quint64 itemId)
{
    Command command = commandOf(CommandKind::Remove);
    command.id = itemId;
    submit(command);
}

void GroupPlayback::move(quint64 itemId, quint64 afterItemId)
{
    Command command = commandOf(CommandKind::Move);
    command.id = itemId;
    command.placement = afterItemId == 0 ? Placement::Front : Placement::AfterItem;
    command.targetId = afterItemId;
    submit(command);
}

void GroupPlayback::playItem(quint64 itemId)
{
    Command command = commandOf(CommandKind::PlayItem);
    command.id = itemId;
    submit(command);
}

void GroupPlayback::next()
{
    submit(commandOf(CommandKind::Next));
}

void GroupPlayback::previous()
{
    submit(commandOf(CommandKind::Previous));
}

void GroupPlayback::seek(qint64 positionMs)
{
    Command command = commandOf(CommandKind::Seek);
    command.positionNs = positionMs * 1'000'000;
    submit(command);
}

void GroupPlayback::play()
{
    submit(commandOf(CommandKind::Play));
}

void GroupPlayback::pause()
{
    submit(commandOf(CommandKind::Pause));
}

void GroupPlayback::clear()
{
    submit(commandOf(CommandKind::Clear));
}

void GroupPlayback::setShuffle(bool shuffle)
{
    Command command = commandOf(CommandKind::SetShuffle);
    command.flag = shuffle;
    submit(command);
}

void GroupPlayback::setRepeat(RepeatMode repeat)
{
    Command command = commandOf(CommandKind::SetRepeat);
    command.repeat = repeat;
    submit(command);
}

void GroupPlayback::playSongs(const QList<Song> &songs, int startRow)
{
    if (songs.isEmpty() || !allowed(commandOf(CommandKind::Clear))) {
        submit(commandOf(CommandKind::Clear));
        return;
    }
    submit(commandOf(CommandKind::Clear));
    quint32 lastRequest = 0;
    for (const Song &song : songs) {
        Command command = commandOf(CommandKind::Add);
        command.song = toSongInfo(song);
        submit(command, &lastRequest);
    }
    if (m_hostRig) {
        const GroupState &current = state();
        if (startRow >= 0 && startRow < current.queue.size()) {
            playItem(current.queue.at(startRow).itemId);
        }
    } else {
        // The member knows the ids of the new items when the host has answered the last command.
        m_playRequest = lastRequest;
        m_playRow = startRow;
    }
}

void GroupPlayback::enqueue(const QList<Song> &songs, Placement placement)
{
    if (m_role == Role::Member && state().mode != GroupMode::Equal) {
        for (const Song &song : songs) {
            suggest(song);
        }
        Q_EMIT suggested(int(songs.size()));
        return;
    }
    if (placement == Placement::AfterCurrent) {
        // Each song goes right after the current song, so the last song goes first.
        for (auto it = songs.crbegin(); it != songs.crend(); ++it) {
            add(*it, placement);
        }
        return;
    }
    for (const Song &song : songs) {
        add(song, placement);
    }
}

void GroupPlayback::suggest(const Song &song)
{
    Command command = commandOf(CommandKind::Suggest);
    command.song = toSongInfo(song);
    submit(command);
}

void GroupPlayback::accept(quint64 suggestionId, bool atEnd)
{
    Command command = commandOf(CommandKind::Accept);
    command.id = suggestionId;
    command.placement = atEnd ? Placement::End : Placement::AfterCurrent;
    submit(command);
}

void GroupPlayback::reject(quint64 suggestionId)
{
    Command command = commandOf(CommandKind::Reject);
    command.id = suggestionId;
    submit(command);
}

void GroupPlayback::withdraw(quint64 suggestionId)
{
    Command command = commandOf(CommandKind::Withdraw);
    command.id = suggestionId;
    submit(command);
}

// ---- The player follows the session ----

quint64 GroupPlayback::playerItemId() const
{
    return m_rowItems.value(m_queueOfPlayer.currentIndex(), 0);
}

int GroupPlayback::rowOf(quint64 itemId) const
{
    return itemId == 0 ? -1 : int(m_rowItems.indexOf(itemId));
}

QString GroupPlayback::trackKey(quint64 itemId)
{
    // The serial makes a new key for each play of an item, so that a repeat of one item is a new track for the members.
    return QStringLiteral("%1.%2").arg(itemId).arg(++m_trackSerial);
}

quint64 GroupPlayback::itemOfTrack(const QString &trackId)
{
    return trackId.section(QLatin1Char('.'), 0, 0).toULongLong();
}

Song GroupPlayback::songFor(quint64 itemId, const GroupState &state) const
{
    const QueueItem *item = state.find(itemId);
    return item ? m_config.songResolver(item->song) : Song();
}

void GroupPlayback::scheduleReconcile()
{
    if (!m_reconcilePending) {
        m_reconcilePending = true;
        QMetaObject::invokeMethod(
            this,
            [this] {
                m_reconcilePending = false;
                reconcile();
            },
            Qt::QueuedConnection);
    }
}

void GroupPlayback::reconcile()
{
    if (!m_inGroup || m_reconnecting) {
        return;
    }
    if (m_reconciling) {
        scheduleReconcile();
        return;
    }
    QScopedValueRollback guard(m_reconciling, true);
    if (m_hostRig) {
        reconcileHost(m_hostRig->link.session().state());
    } else if (m_memberRig) {
        reconcileMember(m_memberRig->link.session().state());
    }
    refreshModels();
}

void GroupPlayback::refreshModels()
{
    const GroupState &current = state();
    m_queueModel.setState(current);
    m_membersModel.setState(current, selfId());
    m_suggestionsModel.setState(current, selfId());

    // Tell the changes of the properties that come from the state.
    const Shown shown{current.mode,   current.shuffle, current.repeat, groupName(), canControl(),
                      int(current.members.size()), int(current.suggestions.size())};
    if (shown.memberCount != m_shown.memberCount) {
        m_shown.memberCount = shown.memberCount;
        Q_EMIT membersChanged();
    }
    if (shown.suggestionCount != m_shown.suggestionCount) {
        m_shown.suggestionCount = shown.suggestionCount;
        Q_EMIT suggestionsChanged();
    }
    if (shown.shuffle != m_shown.shuffle || shown.repeat != m_shown.repeat) {
        m_shown.shuffle = shown.shuffle;
        m_shown.repeat = shown.repeat;
        Q_EMIT playbackStateChanged();
    }
    if (shown.mode != m_shown.mode) {
        m_shown.mode = shown.mode;
        Q_EMIT modeChanged();
    }
    if (shown.canControl != m_shown.canControl) {
        m_shown.canControl = shown.canControl;
        Q_EMIT canControlChanged();
    }
    if (shown.groupName != m_shown.groupName) {
        m_shown.groupName = shown.groupName;
        Q_EMIT groupNameChanged();
    }
}

void GroupPlayback::mirrorQueue(const GroupState &state, bool stopPlayer)
{
    if (stopPlayer && m_controller.isActive()) {
        m_controller.localStop();
    }
    QSet<quint64> wanted;
    for (const QueueItem &item : state.queue) {
        wanted.insert(item.itemId);
    }
    for (int row = int(m_rowItems.size()) - 1; row >= 0; --row) {
        if (!wanted.contains(m_rowItems.at(row))) {
            m_queueOfPlayer.removeAt(row);
            m_rowItems.removeAt(row);
        }
    }
    const QSet<quint64> present(m_rowItems.cbegin(), m_rowItems.cend());
    QList<Song> added;
    for (const QueueItem &item : state.queue) {
        if (!present.contains(item.itemId)) {
            added.append(m_config.songResolver(item.song));
            m_rowItems.append(item.itemId);
        }
    }
    if (!added.isEmpty()) {
        m_queueOfPlayer.append(added);
    }
    for (int row = 0; row < state.queue.size(); ++row) {
        const quint64 itemId = state.queue.at(row).itemId;
        if (m_rowItems.at(row) != itemId) {
            const int from = int(m_rowItems.indexOf(itemId, row));
            m_queueOfPlayer.move(from, row);
            m_rowItems.move(from, row);
        }
    }
}

void GroupPlayback::setPlayerCurrent(quint64 itemId)
{
    const int row = rowOf(itemId);
    if (row >= 0 && row != m_queueOfPlayer.currentIndex()) {
        m_queueOfPlayer.setCurrentIndex(row);
    }
}

void GroupPlayback::updateUpcoming(const GroupState &state)
{
    // The upcoming item of the session follows the current item of the session. The player may still play the item before it.
    const quint64 playerItem = playerItemId();
    quint64 wanted = 0;
    if (playerItem != 0 && playerItem == state.currentItemId) {
        wanted = state.upcomingItemId;
    } else if (waitsForOwnEnd(state)) {
        wanted = state.currentItemId;
    }
    if (wanted == m_upcomingGiven) {
        return;
    }
    m_upcomingGiven = wanted;
    m_controller.setUpcoming(wanted != 0 ? std::optional<Song>(upcomingSong(wanted, state)) : std::nullopt);
}

Song GroupPlayback::upcomingSong(quint64 itemId, const GroupState &state) const
{
    const int row = rowOf(itemId);
    return row >= 0 ? m_queueOfPlayer.songAt(row) : songFor(itemId, state);
}

bool GroupPlayback::waitsForOwnEnd(const GroupState &state) const
{
    const quint64 playerItem = playerItemId();
    return m_role == Role::Member && state.advanced && !m_advanceExpired && state.currentItemId != 0 && playerItem != 0
        && playerItem != state.currentItemId && state.currentItemId == m_upcomingGiven && m_controller.isActive();
}

void GroupPlayback::reconcileHost(const GroupState &state)
{
    HostRig &rig = *m_hostRig;
    const quint64 target = state.currentItemId;
    const bool restart = std::exchange(m_hostRestart, false);
    const std::optional<qint64> seek = std::exchange(m_hostSeek, std::nullopt);
    // The player went on with the upcoming song by itself, and the session starts exactly this item.
    const bool follow = restart && target != 0 && target == std::exchange(m_followItem, 0);
    const bool jump = !follow && (restart || (target != 0 && playerItemId() != target) || (target == 0 && m_controller.isActive()));

    mirrorQueue(state, jump);
    if (target == 0) {
        if (m_hostHasTrack) {
            rig.syncHost.stopTrack();
            m_hostHasTrack = false;
        }
    } else if (follow) {
        setPlayerCurrent(target);
        rig.syncHost.adoptTrack(trackKey(target));
        m_hostHasTrack = true;
    } else if (jump) {
        setPlayerCurrent(target);
        rig.syncHost.startTrack(trackKey(target), QString(), m_config.startLeadNs, state.playing);
        m_hostHasTrack = true;
    } else {
        if (state.playing != m_hostPlaying) {
            rig.syncHost.setPaused(!state.playing);
        }
        if (seek) {
            if (m_controller.isActive()) {
                rig.syncHost.seekTo(*seek);
            } else {
                // The song ended and nothing follows: hold the song paused at the start.
                rig.syncHost.startTrack(trackKey(target), QString(), m_config.startLeadNs, false);
            }
        }
    }
    m_hostPlaying = state.playing;
    updateUpcoming(state);
}

bool GroupPlayback::isAheadOfSession(const GroupState &state) const
{
    const quint64 playerItem = playerItemId();
    if (m_aheadItem == 0 || playerItem != m_aheadItem || state.currentItemId == playerItem || state.upcomingItemId != playerItem
        || m_advanceExpired) {
        return false;
    }
    // A state of the host for another item says that the session jumped, and the player is not ahead.
    return !m_pendingSync || m_pendingSync->trackId.isEmpty() || itemOfTrack(m_pendingSync->trackId) == playerItem;
}

void GroupPlayback::reconcileMember(const GroupState &state)
{
    const quint64 target = state.currentItemId;
    const bool waiting = waitsForOwnEnd(state) || isAheadOfSession(state);
    if (waiting) {
        if (!m_advanceTimer.isActive()) {
            m_advanceTimer.start();
        }
    } else {
        m_advanceTimer.stop();
    }
    const quint64 playerItem = playerItemId();
    const bool jump = !waiting && ((target != 0 && playerItem != target) || (target == 0 && m_controller.isActive()));
    if (!waiting && playerItem == target) {
        m_advanceExpired = false;
        m_aheadItem = 0;
    }
    mirrorQueue(state, jump);
    if (jump) {
        // The sync state of the host for the new item loads it. A track that the member adopted is not this item.
        m_memberRig->guest.stop();
        setPlayerCurrent(target);
    }
    updateUpcoming(state);
    deliverSyncState();
}

// ---- Events of the controller ----

void GroupPlayback::onSongFinished(const Song &song, bool playerContinues)
{
    Q_UNUSED(song)
    if (!m_inGroup) {
        return;
    }
    const quint64 upcoming = std::exchange(m_upcomingGiven, 0);
    if (m_hostRig) {
        m_followItem = playerContinues ? upcoming : 0;
        m_hostRig->link.session().trackFinished();
        m_followItem = 0;
    } else if (playerContinues && upcoming != 0) {
        followPlayer(upcoming);
    }
    reconcile();
}

void GroupPlayback::onSongFailed(const Song &song, const QString &reason, bool playerContinues)
{
    if (!m_inGroup) {
        return;
    }
    Q_EMIT songSkippedLocally(song.id, song.title, reason);
    const quint64 upcoming = std::exchange(m_upcomingGiven, 0);
    if (m_hostRig) {
        // The host has the clock of the group and cannot play the song, so the group goes on with the next song. When no song of the
        // queue can play, the group pauses.
        if (++m_hostFailures >= std::max<qsizetype>(1, m_hostRig->link.session().state().queue.size())) {
            m_hostFailures = 0;
            if (playerContinues) {
                m_controller.localStop();
            }
            pause();
        } else {
            m_followItem = playerContinues ? upcoming : 0;
            m_hostRig->link.session().trackFinished();
            m_followItem = 0;
        }
    } else if (playerContinues) {
        // The player went on with the upcoming song. This is right only when the group has gone on too.
        const GroupState &current = state();
        if (upcoming != 0 && current.currentItemId == upcoming && current.advanced) {
            followPlayer(upcoming);
        } else {
            m_controller.localStop();
        }
    }
    reconcile();
}

void GroupPlayback::followPlayer(quint64 itemId)
{
    m_aheadItem = itemId;
    setPlayerCurrent(itemId);
    m_memberRig->guest.expectAdvance();
}

void GroupPlayback::advanceTimedOut()
{
    // The own player did not end the song. Jump to the song of the group.
    m_advanceExpired = true;
    reconcile();
}

// ---- The gate of the sync states ----

void GroupPlayback::onSyncState(const StateMessage &state)
{
    m_pendingSync = state;
    deliverSyncState();
    if (m_pendingSync && m_aheadItem != 0) {
        scheduleReconcile(); // The held state can say that the session jumped.
    }
}

void GroupPlayback::deliverSyncState()
{
    if (!m_memberRig || !m_inGroup || m_reconnecting || !m_pendingSync) {
        return;
    }
    // The state names the item that plays. The queue of the player must have this item as its current item first.
    // While the player ends the song before it, the state waits for the end.
    if (!m_pendingSync->trackId.isEmpty() && itemOfTrack(m_pendingSync->trackId) != playerItemId()) {
        return;
    }
    const StateMessage state = *std::exchange(m_pendingSync, std::nullopt);
    m_memberRig->guest.handleState(state);
}
} // namespace Araeplay
