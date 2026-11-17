// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/player/playbackcontroller.h"
#include "group/clock.h"
#include "group/controllersyncplayer.h"
#include "group/groupguesttransport.h"
#include "group/groupmodels.h"
#include "group/peerwatchdog.h"
#include "group/sessionmessages.h"
#include "group/sessionstate.h"
#include "group/syncmessages.h"

#include <QObject>
#include <QTimer>

#include <QPointer>

#include <functional>
#include <memory>
#include <optional>

namespace Araeplay
{
class DiscoveryBrowserBackend;
class DiscoveryPublisher;
class GroupBrowser;

/// Connects the group session to the real player (DESIGN.md section 6.14).
///
/// One object serves a device as the host of a group, as a member of a group, or as neither. In a group, the queue of the player is the queue
/// of the group. The own queue of the user waits aside and comes back, paused at its old position, when the device leaves the group.
/// The object puts the controller in the external sequencing, and it installs a transport delegate: the transport commands of the user
/// (the buttons, MPRIS, the media keys) become commands of the session. The session decides, and the player follows.
///
/// - Host: a command goes to the session of the host. The player of the host reports its position and the end of each song.
///   `SyncHost` sends the clock state to the members.
/// - Member: the session state of the host gives the queue. `SyncGuest` follows the clock state of the host.
/// - Gapless: the session names the upcoming item early. Every device gives that song to its controller as the next file.
///   When the song ends, every player goes on by itself, and the drift control keeps the players in step.
/// - A song that this device cannot play is skipped for this device only. The device stays in the group and plays the next song in step.
///
/// Volume, equalizer, and ReplayGain stay local, and so does the mute. The stream address comes from the stream address function of the
/// controller, so each device streams with its own account. The play queue of the server is not part of this class: the owner of the
/// queue sync stops it when inGroupChanged() comes.
///
/// The controller, the queue of the controller, and the clock must outlive the object. All calls must come from the thread of the object.
class GroupPlayback : public QObject
{
    Q_OBJECT
    /// True when this device is in a group: it hosts one, or it has joined one.
    Q_PROPERTY(bool inGroup READ inGroup NOTIFY inGroupChanged)
    /// True while a join is under way.
    Q_PROPERTY(bool joining READ isJoining NOTIFY joiningChanged)
    /// False while the application cannot host or join a group, for example in offline mode: a group needs the server for the songs.
    /// host() and join() then do nothing and send unavailable(). A group that exists is not affected.
    Q_PROPERTY(bool available READ isAvailable NOTIFY availableChanged)
    /// True while a member has lost the connection to the host and joins again (see reconnecting()). inGroup stays true.
    Q_PROPERTY(bool reconnecting READ isReconnecting NOTIFY reconnectingChanged)
    Q_PROPERTY(Role role READ role NOTIFY roleChanged)
    Q_PROPERTY(Araeplay::GroupMode mode READ mode NOTIFY modeChanged)
    /// True when the user can change the queue and the transport. A member cannot in mode 2.
    Q_PROPERTY(bool canControl READ canControl NOTIFY canControlChanged)
    /// The name of the group. A member shows the name of the host.
    Q_PROPERTY(QString groupName READ groupName NOTIFY groupNameChanged)
    /// The join key of the host. Empty for a member.
    Q_PROPERTY(QString joinKey READ joinKey NOTIFY joinKeyChanged)
    Q_PROPERTY(bool shuffle READ shuffle NOTIFY playbackStateChanged)
    Q_PROPERTY(Araeplay::RepeatMode repeat READ repeat NOTIFY playbackStateChanged)
    /// Mute the output of this device. It does not change the volume, and no other device is affected. The mute ends when the device leaves.
    Q_PROPERTY(bool mute READ isMuted WRITE setMute NOTIFY muteChanged)
    /// The number of members, the host included. 0 outside of a group.
    Q_PROPERTY(int memberCount READ memberCount NOTIFY membersChanged)
    /// The number of open suggestions. 0 outside of a group.
    Q_PROPERTY(int suggestionCount READ suggestionCount NOTIFY suggestionsChanged)
    /// Manual offset of the audio device of this device, in milliseconds. It is added to the target position of a member, so a positive
    /// value plays later audio (use it when the output has a delay, for example a Bluetooth speaker). The host is the clock of the group
    /// and has no offset: its value is kept but has no effect. A value out of range gives the nearest limit.
    Q_PROPERTY(int latencyOffsetMs READ latencyOffsetMs WRITE setLatencyOffsetMs NOTIFY latencyOffsetMsChanged)
    /// Member: true after the probe at the join when the group may use another server (see suggestsOtherServer()). It ends with the group.
    Q_PROPERTY(bool otherServerSuspected READ otherServerSuspected NOTIFY otherServerSuspectedChanged)
    Q_PROPERTY(int minLatencyOffsetMs READ minLatencyOffsetMs CONSTANT)
    Q_PROPERTY(int maxLatencyOffsetMs READ maxLatencyOffsetMs CONSTANT)
    Q_PROPERTY(QAbstractItemModel *members READ members CONSTANT)
    Q_PROPERTY(QAbstractItemModel *queue READ queue CONSTANT)
    Q_PROPERTY(QAbstractItemModel *suggestions READ suggestions CONSTANT)
    /// The groups on the local network. Null when the object has no discovery backend.
    Q_PROPERTY(Araeplay::GroupBrowser *browser READ browser CONSTANT)

public:
    enum class Role {
        None,
        Host,
        Member,
    };
    Q_ENUM(Role)

    /// Makes the song for the player from the text of the session. The default fills the id, the title, the artist, and the album.
    /// The application can fill more fields (the length, the ReplayGain values) from the library.
    using SongResolver = std::function<Song(const SongInfo &)>;

    /// The result of the check of one probe song on the own server (DESIGN.md section 6.14).
    enum class SongCheck {
        Match, ///< The server has the song, and the title and the artist are the same.
        NoMatch, ///< The server does not have the song, or the title or the artist differ.
        Unknown, ///< The check did not work (network error). It says nothing about the server.
    };
    /// Looks up a song on the own server. The function calls "done" once, later or at once.
    using SongChecker = std::function<void(const QString &songId, const QString &title, const QString &artist, std::function<void(SongCheck)> done)>;
    /// Gives up to "count" songs of the library for the probe of the host.
    using SongSampler = std::function<QList<SongInfo>(int count)>;

    struct Config {
        SongResolver songResolver;
        /// Host: songs for the probe when the queue has too few songs. Optional.
        SongSampler sampleSongs;
        /// Member: the check of the probe songs on the own server. Without it, the member makes no probe.
        SongChecker checkSong;
        /// The time that the probe waits for the answers. Songs without an answer count as unknown.
        int probeTimeoutMs = 10000;
        /// The clock of the sync. Null means the system clock.
        const Clock *clock = nullptr;
        /// The discovery of groups. Both are optional. The objects must outlive this object.
        DiscoveryPublisher *publisher = nullptr;
        DiscoveryBrowserBackend *browserBackend = nullptr;
        /// The time between the start of a song and the first sound on all devices.
        qint64 startLeadNs = 500'000'000;
        /// The time that a member waits for its own player to end the song before it jumps to the next song.
        int advanceTimeoutMs = 3000;
        /// The check for peers that have vanished. It is used by the transport of the host and the transport of a member.
        PeerWatchdog::Config liveness;
        /// A member that lost the connection joins again with the same address and key. It waits `reconnectFirstDelayMs` before the
        /// first new try, and twice as long before each next try, up to `reconnectMaxDelayMs`. It gives up after `reconnectBudgetMs`.
        int reconnectFirstDelayMs = 500;
        int reconnectMaxDelayMs = 8000;
        int reconnectBudgetMs = 60000;
    };

    GroupPlayback(PlaybackController &controller, const Config &config, QObject *parent = nullptr);
    ~GroupPlayback() override;

    bool inGroup() const
    {
        return m_inGroup;
    }
    bool isJoining() const
    {
        return m_joining;
    }
    bool isReconnecting() const
    {
        return m_reconnecting;
    }
    Role role() const
    {
        return m_role;
    }
    GroupMode mode() const;
    int memberCount() const;
    int suggestionCount() const;
    static constexpr int minLatencyOffsetMs()
    {
        return -500;
    }
    static constexpr int maxLatencyOffsetMs()
    {
        return 500;
    }
    int latencyOffsetMs() const
    {
        return m_latencyOffsetMs;
    }
    void setLatencyOffsetMs(int offsetMs);
    bool otherServerSuspected() const
    {
        return m_otherServerSuspected;
    }
    bool canControl() const;
    QString groupName() const;
    QString joinKey() const;
    bool shuffle() const;
    RepeatMode repeat() const;
    /// True when the probe says that the group may use another server: less than half of the checked songs match.
    /// Without a checked song there is no reason for a warning.
    Q_INVOKABLE static constexpr bool suggestsOtherServer(int matched, int checked)
    {
        return checked > 0 && 2 * matched < checked;
    }
    bool isMuted() const
    {
        return m_muted;
    }
    void setMute(bool muted);
    /// The port of the host. 0 for a device that does not host.
    quint16 port() const;
    /// The state of the session as this device knows it. An empty state when the device is not in a group.
    const GroupState &state() const;
    /// The id of this device in the group. 0 for the host.
    quint32 selfId() const;

    QAbstractItemModel *members()
    {
        return &m_membersModel;
    }
    QAbstractItemModel *queue()
    {
        return &m_queueModel;
    }
    QAbstractItemModel *suggestions()
    {
        return &m_suggestionsModel;
    }
    GroupBrowser *browser() const
    {
        return m_browser;
    }
    /// Start or stop the search for groups on the network. Return false when the system has no mDNS service.
    Q_INVOKABLE bool startBrowsing();
    Q_INVOKABLE void stopBrowsing();

    /// Start a group. The port 0 selects a free port. Return false when the device cannot listen or is in a group already.
    /// The group name is the label of the group. The display name is the name of the host in the member list and in the queue.
    Q_INVOKABLE bool host(const QString &groupName, const QString &displayName, Araeplay::GroupMode mode, quint16 port = 0);
    /// Join a group. The signal joinFailed() comes when it does not work. The state `inGroup` is true when the join has worked.
    Q_INVOKABLE void join(const QString &address, quint16 port, const QString &key, const QString &name);
    /// True when the text is a join key (see JoinKey).
    Q_INVOKABLE static bool isValidJoinKey(const QString &text);
    /// Leave the group, or end it when this device is the host. The own queue comes back.
    Q_INVOKABLE void leave();
    /// Host only: change the mode. A member that calls this gets commandRefused().
    Q_INVOKABLE void setMode(Araeplay::GroupMode mode);
    /// Host only: remove a member. The join key changes.
    Q_INVOKABLE void kick(quint32 memberId);

    /// The commands. A member sends them to the host, and the host decides. The signal commandRefused() comes when a command does not work.
    void add(const Song &song, Araeplay::Placement placement = Araeplay::Placement::End);
    Q_INVOKABLE void remove(quint64 itemId);
    /// Move an item after another item. The id 0 puts it at the front.
    Q_INVOKABLE void move(quint64 itemId, quint64 afterItemId);
    Q_INVOKABLE void playItem(quint64 itemId);
    Q_INVOKABLE void next();
    Q_INVOKABLE void previous();
    void seek(qint64 positionMs);
    void play();
    void pause();
    Q_INVOKABLE void clear();
    void setShuffle(bool shuffle);
    void setRepeat(Araeplay::RepeatMode repeat);

    /// Put songs in the queue of the group: at the end, or after the current song (the order of the songs stays). A member in mode 2 cannot
    /// change the queue. Its songs become suggestions, and the host chooses the place. A refusal comes with commandRefused().
    /// "placement" is Placement::End or Placement::AfterCurrent.
    void enqueue(const QList<Song> &songs, Araeplay::Placement placement);

    /// Suggestions (mode 2). A member suggests a song and withdraws its own suggestion. The host accepts or rejects.
    void suggest(const Song &song);
    Q_INVOKABLE void accept(quint64 suggestionId, bool atEnd);
    Q_INVOKABLE void reject(quint64 suggestionId);
    Q_INVOKABLE void withdraw(quint64 suggestionId);

    bool isAvailable() const
    {
        return m_available;
    }
    void setAvailable(bool available);

Q_SIGNALS:
    void availableChanged();
    /// host() or join() was refused because the group is not available (see the property "available").
    void unavailable();
    void inGroupChanged();
    void joiningChanged();
    void reconnectingChanged();
    /// A member that had lost the connection is in the group again.
    void reconnected();
    void roleChanged();
    void modeChanged();
    void canControlChanged();
    void groupNameChanged();
    void joinKeyChanged();
    void playbackStateChanged();
    void muteChanged();
    void membersChanged();
    void suggestionsChanged();
    void latencyOffsetMsChanged();
    void otherServerSuspectedChanged();

    // Events and notices. The interface maps them to texts.
    void notice(const Araeplay::Notice &notice);
    void memberJoined(const QString &name);
    void memberLeft(const QString &name);
    void suggestionAdded(const Araeplay::Suggestion &suggestion);
    /// A member in mode 2 used the queue functions, and the songs went to the host as suggestions. "count" is the number of songs.
    void suggested(int count);
    void suggestionResolved(const Araeplay::Suggestion &suggestion, Araeplay::SuggestionEnd end);
    /// A command did not work. For Stale, PlayWins, and SeekTaken the name is the name of the member whose command won.
    void commandRefused(Araeplay::CommandResult reason, const QString &winnerName);
    /// This device cannot play a song. It stays silent for this song and stays in the group.
    void songSkippedLocally(const QString &songId, const QString &title, const QString &reason);
    /// The group ended for this device: the host ended it (SessionEnded), the host removed the device (Kicked), or the connection was lost.
    void sessionEnded(Araeplay::GroupGuestTransport::Error reason);
    void joinFailed(Araeplay::GroupGuestTransport::Error reason);
    void joinKeyRotated(const QString &newKey);
    /// Member: the probe at the join ended. "checked" is the number of songs that gave an answer (match or no match).
    /// The join is never blocked. See `suggestsOtherServer()`.
    void serverProbeFinished(int matched, int checked);

private:
    class Delegate;
    bool m_available = true;
    struct HostRig;
    struct MemberRig;
    /// The own queue of the user, kept aside while the device is in a group.
    struct OwnQueue {
        QList<Song> songs;
        int row = -1;
        qint64 positionMs = 0;
        bool shuffle = false;
        PlayQueueModel::RepeatMode repeat = PlayQueueModel::RepeatOff;
    };

    // The group life.
    void enterGroup(Role role);
    void leaveGroup();
    void attachHostRig(HostRig *rig);
    void attachMemberRig(MemberRig *rig);
    void dropRigs();
    void failJoin(GroupGuestTransport::Error reason);
    /// Open the connection of a member with the data of m_rejoin.
    void connectMember();
    /// A reason after which a new try can work: the link broke, or the host was busy or full for the moment.
    static bool canReconnectAfter(GroupGuestTransport::Error reason);
    void beginReconnect();
    void scheduleReconnect();
    void endReconnect();
    template<typename Session>
    void forwardEvents(Session &session);

    // The server probe of a member.
    void startProbe(const QList<ProbeSample> &samples);
    void finishProbe();
    void cancelProbe();
    void setOtherServerSuspected(bool suspected);

    // The commands.
    /// Run a command: the host applies it, a member sends it. A member gets the request id in "requestId".
    CommandResult submit(const Command &command, quint32 *requestId = nullptr);
    bool allowed(const Command &command) const;
    void playSongs(const QList<Song> &songs, int startRow);
    void handleResult(quint32 requestId, CommandResult result, const QString &winnerName);

    // The player follows the session.
    /// Bring the player to the state of the session. It runs after every change of the state.
    void reconcile();
    void reconcileHost(const GroupState &state);
    void reconcileMember(const GroupState &state);
    /// Make the rows of the queue of the player the queue of the session. Stop the player first when "stopPlayer" is true.
    void mirrorQueue(const GroupState &state, bool stopPlayer);
    quint64 playerItemId() const;
    int rowOf(quint64 itemId) const;
    /// Make the song of an item the current song of the queue of the player. The controller loads nothing when it is not active.
    void setPlayerCurrent(quint64 itemId);
    /// Give the controller the song that follows the song that the player plays now.
    void updateUpcoming(const GroupState &state);
    Song songFor(quint64 itemId, const GroupState &state) const;
    /// The song of an item for the player: the entry of the queue of the player when it has one (it can hold data that the
    /// application filled in, for example the ReplayGain values), else the song of the resolver.
    Song upcomingSong(quint64 itemId, const GroupState &state) const;
    void refreshModels();
    void scheduleReconcile();

    // Events of the controller.
    void onSongFinished(const Song &song, bool playerContinues);
    void onSongFailed(const Song &song, const QString &reason, bool playerContinues);
    /// The player went on with the upcoming song. Member: take it as the playing song.
    void followPlayer(quint64 itemId);
    /// Member: the session has named the next item as current, but the own player has not ended the song yet.
    bool waitsForOwnEnd(const GroupState &state) const;
    /// Member: the own player ended the song and went on, but the session has not named the next item as current yet.
    bool isAheadOfSession(const GroupState &state) const;

    // The sync states of the host reach the member through a gate. It holds a state until the queue of the player is ready for it.
    void onSyncState(const StateMessage &state);
    void deliverSyncState();
    void advanceTimedOut();

    QString trackKey(quint64 itemId);
    static quint64 itemOfTrack(const QString &trackId);

    PlaybackController &m_controller;
    PlayQueueModel &m_queueOfPlayer;
    Config m_config;
    SystemClock m_systemClock;
    const Clock &m_clock;
    ControllerSyncPlayer m_syncPlayer;
    std::unique_ptr<Delegate> m_delegate;
    GroupBrowser *m_browser = nullptr;
    GroupQueueModel m_queueModel;
    GroupMembersModel m_membersModel;
    GroupSuggestionsModel m_suggestionsModel;

    /// The values of the properties that the signals told last.
    struct Shown {
        GroupMode mode = GroupMode::Equal;
        bool shuffle = false;
        RepeatMode repeat = RepeatMode::Off;
        QString groupName;
        bool canControl = true;
        int memberCount = 0;
        int suggestionCount = 0;
    };
    Shown m_shown;

    Role m_role = Role::None;
    bool m_inGroup = false;
    bool m_joining = false;
    bool m_reconnecting = false;
    bool m_muted = false;
    int m_latencyOffsetMs = 0;
    bool m_otherServerSuspected = false;
    HostRig *m_hostRig = nullptr;
    MemberRig *m_memberRig = nullptr;
    GroupState m_emptyState;
    OwnQueue m_own;
    QByteArray m_groupId;

    /// The item for each row of the queue of the player.
    QList<quint64> m_rowItems;
    /// The item that the controller got as the upcoming song, or 0.
    quint64 m_upcomingGiven = 0;
    quint64 m_trackSerial = 0;
    /// The item that the player went on with at the end of a song, until the session has started it.
    quint64 m_followItem = 0;
    bool m_reconcilePending = false;
    bool m_reconciling = false;

    // Host.
    bool m_hostRestart = false; ///< The session started an item (again).
    std::optional<qint64> m_hostSeek;
    bool m_hostHasTrack = false;
    bool m_hostPlaying = false;
    int m_hostFailures = 0;

    // Member.
    /// What a member needs to join again. It lives in memory only, until the member leaves or the group ends for it.
    struct Rejoin {
        QString address;
        quint16 port = 0;
        QString key;
        QString name;
        QByteArray guestId;
    };
    Rejoin m_rejoin;
    GroupState m_frozenState; ///< The state at the loss, shown while the member joins again.
    QTimer m_reconnectTimer;
    QTimer m_reconnectBudgetTimer;
    int m_reconnectTries = 0;
    std::optional<StateMessage> m_pendingSync;
    QTimer m_advanceTimer;
    struct Probe {
        quint64 serial = 0; ///< A new value for each probe. An answer with an old value is dropped.
        int pending = 0;
        int matched = 0;
        int checked = 0;
        bool running = false;
    };
    Probe m_probe;
    QTimer m_probeTimer;
    bool m_advanceExpired = false;
    quint64 m_aheadItem = 0; ///< The item that the own player went on with, until the session names it.

    // A play of a list by a member: the item to play when the last add is done.
    quint32 m_playRequest = 0;
    int m_playRow = 0;
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::GroupMode)
Q_DECLARE_METATYPE(Araeplay::RepeatMode)
Q_DECLARE_METATYPE(Araeplay::CommandResult)
Q_DECLARE_METATYPE(Araeplay::Notice)
Q_DECLARE_METATYPE(Araeplay::Suggestion)
Q_DECLARE_METATYPE(Araeplay::SuggestionEnd)
