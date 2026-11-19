// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "core/queue/playqueuesync.h"
#include "group/groupplayback.h"
#include "ui/glue/equalizer.h"
#include "ui/glue/queueschedule.h"
#include "ui/glue/queuesharing.h"
#include "ui/glue/queuesongfiller.h"
#include "ui/glue/replaygain.h"
#include "ui/glue/songdetails.h"
#include "ui/glue/songlinks.h"

#include <QObject>
#include <QVariantMap>

#include <functional>
#include <memory>

class QQuickItem;

namespace Araeplay
{
class DiscoveryBrowserBackend;
class DiscoveryPublisher;
class OfflineManager;
class Session;

/// Playback for the user interface: the audio player, the play queue, and the sync of the queue with the server.
///
/// The object follows the session. A new server gets the stream addresses of its client, and the queue
/// that the server stores. When the server goes away, the queue is cleared and the audio stops,
/// because the song ids belong to that server.
///
/// A "list" in the functions below is a map that selects songs of the library cache. The keys are
/// "albumId", "artistId", "genre", "playlistId", "starredOnly", and "sort". All keys are optional.
/// A list holds at most kMaxListSongs songs.
///
/// Group playing: the object owns a GroupPlayback (group()). While the device is in a group, the queue of the player is the queue of
/// the group, the queue sync of the server is suspended, and the functions that change the queue become commands of the group:
/// - play, shufflePlay, and playSong replace the queue of the group. A member in mode 2 cannot do that: the group refuses the command.
/// - playNext, addToQueue, playSongNext, and addSongToQueue put songs in the queue of the group. A member in mode 2 suggests the songs.
/// The group reports a refusal with its signal commandRefused(). Outside of a group, nothing changes. A change of the server ends the group.
///
/// Offline cache: with setOfflineCache(), a song that the cache has plays from its file, and not from the server. A group always streams.
///
/// Offline mode (the offline mode of the session): a song that is not ready offline cannot play. The queue keeps all songs, but next,
/// previous, the end of a song, shuffle, repeat, and the next file for gapless playback skip such songs. The signal offlineNotice() tells
/// it once for each run of skipped songs, and once when no song of the queue can play. The player never opens a stream address then.
/// The saved play queue goes through the queue of writes: the last queue waits for the server while the application is offline, and the
/// application reads the queue of the server again when the server is back (when it could not be read at the start). A group cannot start
/// in offline mode, and the application does not switch to offline mode by itself while a group exists.
///
/// When the play mode "auto continue" is on and the queue ends, the object asks the server for similar songs
/// (getSimilarSongs2, for the artist of the last song) and, if there are none, for random songs.
class Playback : public QObject
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::PlaybackController *controller READ controller CONSTANT)
    Q_PROPERTY(Araeplay::PlayQueueModel *queue READ queue CONSTANT)
    /// The lengths and the start times of the songs of the queue. Null until initialize() has worked.
    Q_PROPERTY(Araeplay::QueueSchedule *schedule READ schedule CONSTANT)
    /// The export and the import of the queue as a text code. Null until initialize() has worked.
    Q_PROPERTY(Araeplay::QueueSharing *sharing READ sharing CONSTANT)
    Q_PROPERTY(Araeplay::Equalizer *equalizer READ equalizer CONSTANT)
    Q_PROPERTY(Araeplay::ReplayGain *replayGain READ replayGain CONSTANT)
    /// The artist id and the album id of the current song, also for a song of a group. Null until initialize() has worked.
    Q_PROPERTY(Araeplay::SongLinks *currentLinks READ currentLinks CONSTANT)
    /// Group playing. Null until initialize() has worked.
    Q_PROPERTY(Araeplay::GroupPlayback *group READ group CONSTANT)
    /// The most kilobits per second that the server sends for a song, or 0 for the original file. The value is one of streamBitRates.
    /// A change applies to the songs that load after it. The song that plays keeps its stream.
    Q_PROPERTY(int maxStreamBitRate READ maxStreamBitRate WRITE setMaxStreamBitRate NOTIFY maxStreamBitRateChanged)
    /// The allowed values of maxStreamBitRate, from 0 up.
    Q_PROPERTY(QList<int> streamBitRates READ streamBitRates CONSTANT)
    /// True when a new server gives its stored play queue to the player. When it is false, the queue stays empty until the user adds songs,
    /// and the stored queue stays on the server until the first write. A change applies to the next server.
    Q_PROPERTY(bool restoreQueue READ restoreQueue WRITE setRestoreQueue NOTIFY restoreQueueChanged)
    /// The seconds between two writes of the queue to the server while a song plays. The value is one of queueWriteIntervals.
    Q_PROPERTY(int queueWriteInterval READ queueWriteInterval WRITE setQueueWriteInterval NOTIFY queueWriteIntervalChanged)
    /// The allowed values of queueWriteInterval, in seconds.
    Q_PROPERTY(QList<int> queueWriteIntervals READ queueWriteIntervals CONSTANT)
    /// Crossfade duration between songs in seconds, from 0 to maxCrossfadeSeconds. 0 uses gapless playback.
    Q_PROPERTY(int crossfadeSeconds READ crossfadeSeconds WRITE setCrossfadeSeconds NOTIFY crossfadeSecondsChanged)
    Q_PROPERTY(int maxCrossfadeSeconds READ maxCrossfadeSeconds CONSTANT)
    /// The reason that the last song did not play, as a translated text. Empty when there is none.
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)

public:
    /// The most songs that one action puts into the queue.
    static constexpr int kMaxListSongs = 2000;
    /// The number of random songs that the host keeps for the probe at the join.
    static constexpr int kProbeSamplePool = 20;
    /// The default of queueWriteInterval, in seconds.
    static constexpr int kDefaultQueueWriteInterval = 15;
    /// The number of songs that auto continue asks the server for.
    static constexpr int kAutoContinueSongs = 50;
    /// The number of similar songs that "play similar" asks the server for.
    static constexpr int kSimilarSongs = 50;

    /// The session must outlive the object.
    explicit Playback(Session *session, QObject *parent = nullptr);
    ~Playback() override;

    /// Use these objects to announce and to find groups, instead of the mDNS service of the system. The objects must outlive this object.
    /// Call this before initialize().
    void setGroupDiscovery(DiscoveryPublisher *publisher, DiscoveryBrowserBackend *browserBackend);

    /// Play the songs that the offline cache has from their files. The manager must outlive this object. Call this before initialize().
    void setOfflineCache(OfflineManager *offline);

    /// Start the audio player. Return false on failure. The error text is then in "error".
    /// Call this once, before any other function.
    bool initialize(const MpvPlayer::Options &options, QString *error = nullptr);

    PlaybackController *controller() const
    {
        return m_controller.get();
    }
    PlayQueueModel *queue()
    {
        return &m_queue;
    }
    QueueSchedule *schedule() const
    {
        return m_schedule.get();
    }
    QueueSharing *sharing() const
    {
        return m_sharing.get();
    }
    Equalizer *equalizer()
    {
        return &m_equalizer;
    }
    /// The player of the application, for the objects that add a filter to it (the visualiser).
    MpvPlayer *player()
    {
        return &m_player;
    }
    /// The standby player used for crossfade transitions.
    MpvPlayer *secondaryPlayer()
    {
        return &m_secondaryPlayer;
    }
    int crossfadeSeconds() const
    {
        return m_crossfadeSeconds;
    }
    void setCrossfadeSeconds(int seconds);
    static constexpr int maxCrossfadeSeconds()
    {
        return PlaybackController::kMaxCrossfadeSeconds;
    }
    ReplayGain *replayGain()
    {
        return &m_replayGain;
    }
    SongLinks *currentLinks() const
    {
        return m_links.get();
    }
    GroupPlayback *group() const
    {
        return m_group.get();
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }
    int maxStreamBitRate() const
    {
        return m_maxStreamBitRate;
    }
    /// A value that is not in streamBitRates() does nothing. The next file of the player gets the new value at once.
    void setMaxStreamBitRate(int kbps);
    static QList<int> streamBitRates();

    bool restoreQueue() const
    {
        return m_restoreQueue;
    }
    void setRestoreQueue(bool restore);
    int queueWriteInterval() const
    {
        return m_queueWriteInterval;
    }
    /// A value that is not in queueWriteIntervals() does nothing. A running interval starts again.
    void setQueueWriteInterval(int seconds);
    static QList<int> queueWriteIntervals();

    /// Replace the queue with a list and play from the song in "row" of the list.
    /// A list with more songs than kMaxListSongs gives the songs from "row" on.
    Q_INVOKABLE void play(const QVariantMap &list, int row = 0);
    /// Replace the queue with the songs of a list in a random order, and play. The order follows the shuffle
    /// style of the play modes. A list with more songs than kMaxListSongs gives a random sample of them.
    Q_INVOKABLE void shufflePlay(const QVariantMap &list);
    /// Put the songs of a list after the current song.
    Q_INVOKABLE void playNext(const QVariantMap &list);
    /// Put the songs of a list at the end of the queue.
    Q_INVOKABLE void addToQueue(const QVariantMap &list);

    /// Replace the queue with a list of songs (Song values) and play from the song in "row". A list with more songs than kMaxListSongs gives
    /// the songs from "row" on. A value that is not a Song is skipped. The history uses this: its rows are not a list of the library.
    Q_INVOKABLE void playSongList(const QVariantList &songs, int row = 0);
    /// Play songs that are like a song, an album, or an artist ("play similar", a radio). The object asks the server for similar songs
    /// (getSimilarSongs2, at most kSimilarSongs) for "id". When the answer has songs, it replaces the queue with them and plays from the first one.
    /// With a "seed" (a Song value, normally the song of "id") the queue starts with the seed, and the answer follows without the seed.
    /// The queue stays as it is, and message() says why, when the server has no similar song, when the request fails, and in offline mode (no request is made then).
    /// Navidrome may ask outside services for similar songs. The user asks for it with a click, so no setting is needed.
    /// A newer call replaces an older call that waits for its answer. In a group the replace is a command of the group, like play().
    Q_INVOKABLE void playSimilar(const QString &id, const QVariant &seed = {});
    /// Replace the queue with one song and play it. The song is a Song value, for example from a search.
    Q_INVOKABLE void playSong(const QVariant &song);
    /// The same actions for one song. The song is a Song value, for example from LibraryModel::item().
    Q_INVOKABLE void playSongNext(const QVariant &song);
    Q_INVOKABLE void addSongToQueue(const QVariant &song);

    /// Put songs after the current song or at the end of the queue. In a group, the group does it (a member in mode 2 suggests them).
    void enqueue(const QList<Song> &songs, bool afterCurrent);

    Q_INVOKABLE void dismissError();

    /// The bar of the user interface got the new song. This is a step of the trace of the start (see StartTrace). It does nothing when the trace is off.
    /// The bar gives the item whose window shows the first frame after the update.
    Q_INVOKABLE void traceBarUpdated(QQuickItem *bar);
    /// The cover image of the bar is loaded. This is a step of the trace of the start.
    Q_INVOKABLE void traceCoverShown();

    /// Quit the application. While this device hosts a group, the quit ends the group for everyone, so the object does not quit.
    /// It emits quitConfirmationRequested() instead, and the interface asks the user and then quits.
    Q_INVOKABLE void requestQuit();
    /// True when a quit ends a group for other devices, so the user must confirm it.
    bool quitNeedsConfirmation() const;

    /// Stop or resume the writes of the queue to the server. A group session suspends them, because the queue is then the queue of the group.
    /// The state stays when the server changes.
    void setQueueSyncSuspended(bool suspended);

    /// Write the queue to the server and wait until the write has ended (at most two seconds).
    /// Call this when the application quits.
    void shutdown();

Q_SIGNALS:
    /// A short translated message for the user: songs were skipped because they are not ready offline, or no song can play.
    void offlineNotice(const QString &message);
    /// A short translated message about the result of an action of the user, for example "No similar songs found." The interface shows it as a small notice.
    void message(const QString &text);
    void errorChanged();
    void quitConfirmationRequested();
    void maxStreamBitRateChanged();
    void restoreQueueChanged();
    void queueWriteIntervalChanged();
    void crossfadeSecondsChanged();

private:
    enum class Mode {
        Play,
        ShufflePlay,
        PlayNext,
        Append,
    };
    struct Fetched {
        QList<Song> songs;
        int startRow = 0;
    };

    void useList(const QVariantMap &list, int row, Mode mode);
    void applySongs(const QList<Song> &songs, int startRow, Mode mode);
    /// Answer the controller when the queue has ended: get similar or random songs from the server.
    void findMoreSongs(const Song &lastSong);
    /// Follow a change of the server of the session.
    void bindServer();
    /// Read the local copy of the queue and give it to the sync. The sync uses it when the server queue could not be read.
    void restoreFromLocalCopy();
    /// Make the group and its discovery.
    void createGroup();
    /// Read random songs of the library cache for the probe of the host. The library runs in another thread, so the sample
    /// function of the group answers from this list.
    void refreshProbeSamples();
    /// Check a song of the host on the own server for the probe of a member.
    void checkProbeSong(const QString &songId, const QString &title, const QString &artist, std::function<void(GroupPlayback::SongCheck)> done);
    void setError(const QString &message);
    /// The path of the local file of a song for the controller, or an empty text. A file that is gone is reported to the offline cache.
    QString localFile(const Song &song);
    /// The offline cache has other files. The next song of the player gets its file again when its file changed.
    void localFilesChanged(const QStringList &songIds);
    /// True when the song can play now: the application is online, or the offline cache has its file.
    bool isPlayable(const Song &song) const;

    Session *m_session;
    OfflineManager *m_offline = nullptr;
    MpvPlayer m_player;
    MpvPlayer m_secondaryPlayer;
    Equalizer m_equalizer{&m_player};
    ReplayGain m_replayGain;
    PlayQueueModel m_queue;
    std::unique_ptr<PlaybackController> m_controller;
    std::unique_ptr<QueueSchedule> m_schedule;
    std::unique_ptr<QueueSharing> m_sharing;
    std::unique_ptr<SongDetails> m_details;
    std::unique_ptr<QueueSongFiller> m_filler;
    std::unique_ptr<SongLinks> m_links;
    std::unique_ptr<PlayQueueSync> m_sync;
    DiscoveryPublisher *m_publisher = nullptr;
    DiscoveryBrowserBackend *m_browserBackend = nullptr;
    /// The mDNS objects of the system, when setGroupDiscovery() was not called. The group uses them, so they come first.
    std::unique_ptr<DiscoveryPublisher> m_systemPublisher;
    std::unique_ptr<DiscoveryBrowserBackend> m_systemBrowserBackend;
    std::unique_ptr<GroupPlayback> m_group;
    QList<SongInfo> m_probeSamples;
    SubsonicClient *m_client = nullptr;
    QString m_errorMessage;
    int m_maxStreamBitRate = 0;
    bool m_restoreQueue = true;
    int m_queueWriteInterval = kDefaultQueueWriteInterval;
    int m_crossfadeSeconds = 0;
    bool m_queueSyncSuspended = false;
    int m_similarRun = 0; ///< Changes with each call of playSimilar(). The answer of an older call is dropped.
};
} // namespace Araeplay
