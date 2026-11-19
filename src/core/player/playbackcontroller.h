// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/player/mpvplayer.h"
#include "core/player/replaygain.h"
#include "core/queue/playqueuemodel.h"
#include "core/queue/starttrace.h"

#include <QElapsedTimer>
#include <QList>
#include <QMetaObject>
#include <QObject>
#include <QTimer>
#include <QVariant>

#include <functional>
#include <optional>

namespace Araeplay
{
/// Takes over the transport commands of a PlaybackController. An owner that plays the queue for a group installs one.
///
/// The public transport functions of the controller (play(), pause(), next(), previous(), seek(), playIndex(), stop(),
/// playSongs(), setShuffle(), setRepeat()) call the delegate and do nothing else. The delegate acts through the
/// local functions of the controller (localPlay() and so on), or it refuses the command.
class TransportDelegate
{
public:
    virtual ~TransportDelegate() = default;
    virtual void play() = 0;
    virtual void pause() = 0;
    virtual void next() = 0;
    virtual void previous() = 0;
    virtual void seek(qint64 positionMs) = 0;
    virtual void playIndex(int row) = 0;
    virtual void stop() = 0;
    virtual void playSongs(const QList<Song> &songs, int startRow) = 0;
    virtual void setShuffle(bool shuffle) = 0;
    virtual void setRepeat(PlayQueueModel::RepeatMode repeat) = 0;
};

/// Plays the songs of a play queue through an MpvPlayer.
///
/// The controller loads the current song of the queue into the player. It moves to the next song when a
/// song ends, and it follows the shuffle and repeat modes of the queue and the play modes (PlaybackModes).
/// Its state is what the user sees:
/// "playing" is the wish of the user, and "loading" tells that the player has no audio yet.
///
/// The controller does not know the network. The application sets a function that gives the address of
/// a song. The controller never logs the address, because it holds the login token.
/// Local files: the application can also set a function that gives the path of a file on this computer for a song
/// (setLocalFileProvider()). The controller then loads the file and not the address, for the current song and for the next song.
/// A file plays as it is: a seek is a seek in the file. A song that plays from the address, and gets a file while it plays, changes to
/// the file at its next seek. The controller never uses a local file in the external sequencing (a group streams).
///
/// The player and the queue must outlive the controller. The player must be initialized.
/// The repeat mode "one song" plays the current song again as often as the play modes say, and then sets
/// the repeat mode to "off". "Stop after the current song" stops the playback when the current song has
/// ended, makes the next song the current song, and clears itself. With "auto continue", the controller asks
/// for more songs when the last song of the queue ends (see moreSongsNeeded()).
/// A song that cannot play is skipped. The controller stops when the queue has no song that plays.
/// A song that the queue says cannot play (PlayQueueModel::setPlayableFilter(), for example a song that is not ready offline) is skipped
/// the same way, also at the start of the queue and when the user picks it. The signals songsSkipped() and noSongCanPlay() tell it.
/// The next file for gapless playback is always a song that can play.
///
/// Gapless playback: while a song plays, the controller tells the player which song follows (MpvPlayer::setNext()).
/// The queue stays the only source of truth. The controller asks the queue and the play modes again after every
/// change of the queue, the shuffle, the repeat mode, or a play mode, and it sets the next file of the player to match.
/// When the player goes on with the next file by itself, the controller moves the queue to that song and loads nothing.
/// If the next song of the queue is not the file that the player started, the controller stops that file and loads the right
/// song. This happens only when a change of the queue comes in the moment that the song ends.
/// ReplayGain: the controller gives each song a gain (ReplayGainSettings::gainDb()) and passes it to the player with the song,
/// for the current song (MpvPlayer::load()) and for the next song (MpvPlayer::setNext()). With the same triggers as the next
/// file, the controller checks again which gain the playing song and the next song must have. So a change of the options, of
/// the queue, or of the shuffle mode reaches the playing song live, and it reaches the next song before that song starts.
/// Plays: the signals playBegan() and playEnded() tell the start and the end of each play of a song (see there). The controller
/// does not count the time of a play. A listener does that with the state of the controller.
/// Seek in a transcoded stream: the server may not give byte ranges for a stream that it transcodes. So the application can set a
/// second function (setSeekUrlProvider()) that gives the address of a stream which starts later in the song. A seek then loads
/// that address and starts it at its own beginning, and the position of the controller is the start of the stream plus the position
/// of the player. A song for which that function gives no address gets a normal seek in the stream that plays.
/// The reload is no new play and it keeps the next file: the controller sets the next file of the player again after the load.
/// Transport delegate: setTransportDelegate() makes the public transport functions call a TransportDelegate (see there).
/// The local...() functions always act on this controller. Without a delegate, the public functions call them.
/// External sequencing: setExternalSequencing() turns the controller into a player that does not choose songs. It never moves the queue
/// at the end of a song, never reads the next song from the queue, and never skips a song that fails. It emits songFinished() and
/// songFailed(), and the owner decides what follows. The owner gives the song that follows with setUpcoming(), and the controller
/// gives that song to the player as the next file (gapless playback). The seek-address function is not used in this mode.
/// Not gapless: a jump of the user (next, previous, a row of the queue), a song that follows after "stop after current song",
/// and the songs that "auto continue" adds.
class PlaybackController : public QObject
{
    Q_OBJECT
    /// True when the user wants audio: from the start of a song until pause, stop, or the end of the queue.
    Q_PROPERTY(bool playing READ isPlaying NOTIFY playingChanged)
    /// True while the player has no audio yet for a song that it has to play.
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    Q_PROPERTY(bool hasSong READ hasSong NOTIFY currentSongChanged)
    /// True when the next button has a song to go to.
    Q_PROPERTY(bool hasNext READ hasNext NOTIFY hasNextChanged)
    /// The current song of the queue as a Song. An empty song when the queue is empty.
    /// The notification also comes when the data of the song changes (a star, a rating), and the song is the same.
    Q_PROPERTY(QVariant currentSong READ currentSongVariant NOTIFY currentSongInfoChanged)
    Q_PROPERTY(qint64 positionMs READ positionMs NOTIFY positionChanged)
    /// The length of the current song. This is the length that the server gave. The player gives the length only for a song that has none.
    Q_PROPERTY(qint64 durationMs READ durationMs NOTIFY durationChanged)
    /// The stream information of the song that plays: the codec, the bit rate, the sample rate, and the channels, as mpv reports them.
    /// It is empty when no song plays, and from the start of a song until mpv knows the values. It never holds the values of another song.
    Q_PROPERTY(QVariant streamInfo READ streamInfoVariant NOTIFY streamInfoChanged)
    /// The volume from 0 to 100.
    Q_PROPERTY(int volume READ volume WRITE setVolume NOTIFY volumeChanged)
    /// The crossfade time in seconds, from 0 to kMaxCrossfadeSeconds. 0 turns crossfade off and uses gapless playback.
    Q_PROPERTY(int crossfadeSeconds READ crossfadeSeconds WRITE setCrossfadeSeconds NOTIFY crossfadeSecondsChanged)
    /// The active MpvPlayer that owns the current song. Swaps between primary and secondary during crossfade.
    Q_PROPERTY(Araeplay::MpvPlayer *activePlayer READ activePlayer NOTIFY activePlayerChanged)
    /// The playback speed that the user chose, from kMinSpeed to kMaxSpeed. 1 is the normal speed. It applies to all songs.
    Q_PROPERTY(double speed READ speed WRITE setSpeed NOTIFY speedChanged)
    /// True: the pitch stays the same when the speed changes. False: the pitch changes with the speed.
    Q_PROPERTY(bool pitchCorrection READ pitchCorrection WRITE setPitchCorrection NOTIFY pitchCorrectionChanged)
    /// True while the speed of the player belongs to the group. The speed and the pitch correction of the user wait until the group ends.
    Q_PROPERTY(bool speedLocked READ speedLocked NOTIFY speedLockedChanged)
    Q_PROPERTY(double minSpeed READ minSpeed CONSTANT)
    Q_PROPERTY(double maxSpeed READ maxSpeed CONSTANT)
    Q_PROPERTY(double speedStep READ speedStep CONSTANT)

public:
    /// Gives the address of a song for the player. An empty address means that no song can play, for example
    /// because no server is set up.
    using StreamUrlProvider = std::function<QString(const Song &)>;
    /// Gives the path of a file on this computer that has the audio of a song, or an empty text when there is none. The function
    /// shall be fast: the controller calls it each time that it chooses the file of a song.
    using LocalFileProvider = std::function<QString(const Song &)>;
    /// Gives the address of a stream that starts "offsetSeconds" (more than 0) into the song. An empty address means that
    /// the song has no such stream, and a seek uses the stream that plays.
    using SeekUrlProvider = std::function<QString(const Song &, int offsetSeconds)>;
    /// Describes the stream of a song for the trace of the start (see StartTrace). The text holds no address and no login data.
    using StreamTraceProvider = std::function<QString(const Song &)>;

    /// A song that plays longer than this restarts when the user goes to the previous song.
    static constexpr qint64 kRestartThresholdMs = 3000;
    /// Maximum crossfade duration in seconds.
    static constexpr int kMaxCrossfadeSeconds = 12;

    PlaybackController(MpvPlayer *player, PlayQueueModel *queue, QObject *parent = nullptr);

    /// Install an optional standby player for crossfade. Pass nullptr to remove it. The player must be initialized and outlive the controller.
    void setSecondaryPlayer(MpvPlayer *secondary);
    MpvPlayer *activePlayer() const
    {
        return m_activePlayer;
    }
    int crossfadeSeconds() const
    {
        return m_crossfadeSeconds;
    }
    void setCrossfadeSeconds(int seconds);
    double volumeScale() const
    {
        return m_volumeScale;
    }
    /// Scale the output volume of both decks without changing the user volume. The factor stays from 0 to 1.
    void setVolumeScale(double factor);

    void setStreamUrlProvider(StreamUrlProvider provider);
    /// Set the function for the local files, or an empty function for none. It has no effect on a song that plays now.
    /// Call refreshNext() when the files change.
    void setLocalFileProvider(LocalFileProvider provider);
    void setSeekUrlProvider(SeekUrlProvider provider);
    void setStreamTraceProvider(StreamTraceProvider provider);

    /// Ask the provider for the address of the next file again. Call this when the rules of the provider change.
    /// The song that plays keeps its address.
    void refreshNext();

    /// Set the ReplayGain options. The gain of the song that plays and of the next song follows at once.
    void setReplayGain(const ReplayGainSettings &settings);
    const ReplayGainSettings &replayGain() const
    {
        return m_replayGain;
    }

    bool isPlaying() const
    {
        return m_active && m_wantPlaying;
    }
    bool isLoading() const
    {
        return m_active && m_activePlayer->state() == PlaybackState::Loading;
    }
    bool hasSong() const
    {
        return m_queue->currentIndex() >= 0;
    }
    /// True when a song is loaded or loading in the player, also when it is paused.
    bool isActive() const
    {
        return m_active;
    }
    bool hasNext() const
    {
        return m_hasNext;
    }
    QVariant currentSongVariant() const;
    QVariant streamInfoVariant() const
    {
        return QVariant::fromValue(m_activePlayer->streamInfo());
    }
    qint64 positionMs() const
    {
        return m_positionMs;
    }
    qint64 durationMs() const
    {
        return m_durationMs;
    }
    int volume() const
    {
        return m_volume;
    }
    void setVolume(int percent);
    /// Mute the output without a change of the volume. The mute is not stored.
    void setMuted(bool muted);
    /// The volume step of one command of the user (tray scroll, global shortcut), in percent.
    static constexpr int kVolumeStep = 5;
    /// Change the volume by "steps" times kVolumeStep percent. A negative value lowers the volume. The volume stays from 0 to 100.
    Q_INVOKABLE void stepVolume(int steps);

    PlayQueueModel *queue() const
    {
        return m_queue;
    }

    /// Install the delegate for the transport commands, or remove it with nullptr. The controller does not own it.
    /// The delegate must outlive its installation.
    void setTransportDelegate(TransportDelegate *delegate)
    {
        m_delegate = delegate;
    }
    TransportDelegate *transportDelegate() const
    {
        return m_delegate;
    }

    /// Turn the external sequencing on or off (see the class description). A change clears the upcoming song.
    void setExternalSequencing(bool enabled);
    bool externalSequencing() const
    {
        return m_externalSequencing;
    }
    /// Set the song that follows the current song in the external sequencing, or no song. The controller sets it as the next file
    /// of the player. The function has no effect when the external sequencing is off.
    void setUpcoming(const std::optional<Song> &song);

    /// The transport commands. They call the transport delegate when there is one. Else they call the local function of the same name.
    Q_INVOKABLE void play();
    Q_INVOKABLE void pause();
    Q_INVOKABLE void togglePlayPause();
    Q_INVOKABLE void stop();
    Q_INVOKABLE void next();
    Q_INVOKABLE void previous();
    Q_INVOKABLE void seek(qint64 positionMs);
    Q_INVOKABLE void playIndex(int row);
    /// Replace the queue and play from the song in "startRow".
    void playSongs(const QList<Song> &songs, int startRow = 0);
    /// Set the shuffle mode and the repeat mode of the queue. These functions call the transport delegate when there is one.
    Q_INVOKABLE void setShuffle(bool shuffle);
    Q_INVOKABLE void setRepeat(Araeplay::PlayQueueModel::RepeatMode repeat);

    /// The transport commands without the delegate.
    /// Start the current song, or continue after a pause.
    void localPlay();
    void localPause();
    /// Stop the audio and go to the start of the current song. The queue stays.
    void localStop();
    void localNext();
    /// Go to the start of the current song when it has played longer than kRestartThresholdMs. Else go to the previous song.
    void localPrevious();
    void localSeek(qint64 positionMs);
    /// Make a row of the queue the current song and play it from the start.
    void localPlayIndex(int row);
    void localPlaySongs(const QList<Song> &songs, int startRow = 0);
    /// Load the current song of the queue and hold it paused at the start. The wish to play is off. localPlay() starts it.
    void localLoadPaused();

    /// The limits and the step of the speed of the user. Reverse playback does not exist. 0.25 is the lowest speed of the pitch correction of mpv.
    static constexpr double kMinSpeed = 0.25;
    static constexpr double kMaxSpeed = 4.0;
    static constexpr double kSpeedStep = 0.05;
    static constexpr double minSpeed()
    {
        return kMinSpeed;
    }
    static constexpr double maxSpeed()
    {
        return kMaxSpeed;
    }
    static constexpr double speedStep()
    {
        return kSpeedStep;
    }
    double speed() const
    {
        return m_speed;
    }
    /// Set the speed of the user. The value stays from kMinSpeed to kMaxSpeed and has two decimals. The call has no effect while
    /// speedLocked() is true.
    void setSpeed(double speed);
    /// Change the speed by "steps" times kSpeedStep. A negative value slows down.
    Q_INVOKABLE void stepSpeed(int steps);
    bool pitchCorrection() const
    {
        return m_pitchCorrection;
    }
    void setPitchCorrection(bool enabled);
    bool speedLocked() const
    {
        return m_externalSequencing;
    }
    /// The speed that mpv has now: the speed of the user, or the speed of the group in the external sequencing.
    double engineSpeed() const
    {
        return m_engineSpeed;
    }
    /// External sequencing: set the speed of the player for the sync of the group. It is a factor near 1. The speed of the user returns when
    /// the external sequencing ends. The pitch correction is always on in the external sequencing, so a small factor does not change the pitch.
    void setSyncSpeed(double speed);
    /// Read the audio position in the song in seconds (MpvPlayer::audioPts() plus the start of the stream). No value when no audio plays.
    std::optional<double> audioPts() const;
    /// True when the player can seek to this position in the song at once (MpvPlayer::canSeekTo(), with the offset of the stream). A
    /// stream of a transcoder cannot seek to a position that the player has not read yet.
    bool canSeekTo(qint64 positionMs) const;
    /// The position at which a new stream of the current song starts, when a seek to @p positionMs needs a new stream: the whole
    /// second at or after the position. No value when the player can seek there, or when the song has no stream with an offset (the
    /// server sends it as it is, or does not know the offset, or no limit of the bit rate is set).
    std::optional<qint64> reloadStartMs(qint64 positionMs) const;
    /// The answer to moreSongsNeeded(): add the songs to the queue and play the first of them.
    /// An empty list stops the playback. The call does nothing when the controller does not wait for songs.
    void continueWith(const QList<Song> &songs);
    /// Replace the queue and make a song current, without audio. A play command then continues at the position.
    void restore(const QList<Song> &songs, int currentRow, qint64 positionMs);

Q_SIGNALS:
    void playingChanged();
    void loadingChanged();
    void currentSongChanged();
    /// The current song is another song, or its data changed. Unlike currentSongChanged(), this does not mean that another song plays.
    void currentSongInfoChanged();
    void hasNextChanged();
    void positionChanged();
    void durationChanged();
    void streamInfoChanged();
    void volumeChanged();
    void crossfadeSecondsChanged();
    void activePlayerChanged(Araeplay::MpvPlayer *player);
    void speedChanged();
    void pitchCorrectionChanged();
    void speedLockedChanged();
    /// The speed that mpv has changed. A song position moves by this factor of the wall time.
    void engineSpeedChanged(double speed);
    /// The player has loaded the file of the song that it plays. Seeking is possible. This is the signal of the player.
    void fileLoaded();
    /// A seek, or a start after a load, is finished and the audio plays again from the new position. This is the signal of the player.
    void playbackRestarted();
    /// External sequencing: the current song ended. The controller did not move the queue. When "playerContinues" is true,
    /// the player went on with the upcoming song already, and the controller keeps it. A change of the queue to that song loads nothing.
    /// Else the playback is stopped.
    void songFinished(const Araeplay::Song &song, bool playerContinues);
    /// External sequencing: the current song cannot play. The text is the text of the player, or a text of the controller when the song
    /// has no stream address. The controller did not skip the song.
    /// The arguments have the meaning of songFinished().
    void songFailed(const Araeplay::Song &song, const QString &reason, bool playerContinues);
    /// The position jumped inside the current song: a seek, or a restart of the song. The play of the song goes on.
    /// The position is the logical position (see positionMs()).
    void seeked(qint64 positionMs);
    /// A song cannot play. The text is in English and can hold details of the player. It holds no login token.
    void errorOccurred(const QString &message);
    /// A new play of a song begins. This is the case when the controller loads a song (the user plays it, jumps to it, or the
    /// song replaces another song, or a repeat that is not gapless starts it again), and when the player goes on with the next
    /// file or the same file again without a gap. A seek is no new play. The earlier play, if there is one, is over.
    /// The audio of the song may not run yet. The state of the controller (isPlaying(), isLoading()) tells when it runs.
    void playBegan(const Song &song);
    /// The play that began last is over, and no other play follows: the playback was stopped or halted, the end of the queue
    /// came, or the controller waits for more songs.
    void playEnded();
    /// Songs of the queue that cannot play now (see PlayQueueModel::setPlayableFilter()) were skipped on the way to the song that plays.
    /// One signal comes for each step of the user or of the end of a song, with the number of the skipped songs: not one for each song.
    void songsSkipped(int count);
    /// No song of the queue can play now. The controller stopped. The queue stays as it is.
    void noSongCanPlay();
    /// The last song of the queue has ended and the play mode "auto continue" is on. The application answers
    /// with continueWith(). The playback stays in the state "playing" until it does.
    void moreSongsNeeded(const Song &lastSong);

private:
    /// Load the current song of the queue into the player. This is a new play.
    void loadCurrent();
    /// The current song cannot play (the filter of the queue). Go to the next song that can play, or stop.
    void skipCurrentSong();
    /// The stream that starts the current song at "startMs": its address, and the time in the song at which it begins.
    struct StreamStart {
        QString url; ///< The address, or the path of a local file.
        qint64 offsetMs = 0;
        bool local = false; ///< The url is the path of a local file.
    };
    StreamStart streamStartAt(const Song &song, qint64 startMs) const;
    /// The path of the local file of a song. Empty when there is none, and always empty in the external sequencing.
    QString localFileFor(const Song &song) const;
    /// Replace the file of the player with the stream, and set the next file again.
    void loadStream(const StreamStart &start);
    /// Move the song that is ready in the player to the position of m_pendingSeekMs.
    void applyPendingSeek();
    /// Stop the audio and clear the wish to play.
    void halt();
    /// Stop the audio, and make the next song of the queue the current song. The playback does not start.
    void haltAtNext();
    /// Go to the row that the queue gives as next or previous. "forward" selects the direction.
    /// "automatic" is true when the end of a song causes the step, and false when the user does.
    void step(bool forward, bool automatic = false);
    /// Begin the trace of the start of the song in a row of the queue (see StartTrace). The function does nothing when the trace is off.
    /// "playerLoads" is true when the player already has the file of the song (it goes on by itself), so no load command follows.
    void traceRequest(StartTrace::Reason reason, int row, bool playerLoads = false) const;
    /// What follows the current song when it ends.
    struct Continuation {
        enum class Kind {
            Stop, ///< No song follows. This is the end of the queue, or "stop after current song".
            Again, ///< The current song plays again (repeat one song, or repeat all with one song).
            Next, ///< The song in "row" follows.
        };
        Kind kind = Kind::Stop;
        int row = -1;
    };
    Continuation continuation() const;
    /// The player has no next file that the controller knows of. This is the record only, and it does not talk to the player.
    void forgetPrefetch();
    /// The ReplayGain of the song in a row of the queue, in dB.
    double gainFor(int row) const;
    double gainFor(const Song &song, bool albumInOrder) const;
    /// What follows the current song for the prefetch. The song and its gain, or no song.
    struct PrefetchTarget {
        Song song;
        double gainDb = 0.0;
        bool valid = false;
    };
    PrefetchTarget prefetchTarget() const;
    /// External sequencing: handle the end of a song.
    void processExternalEnd(MpvPlayer::EndReason reason, bool continues, const QString &nextId);
    /// True when the queue plays the album of a row in its order: the shuffle is off and a neighbour row has a song of the same album.
    bool playsAlbumInOrder(int row) const;
    /// Set the next file of the player to the song that continuation() gives. Nothing happens when it is that file already.
    void updatePrefetch();
    void handleSongEnded(MpvPlayer *player, MpvPlayer::EndReason reason, bool continues, const QString &nextId);
    void processSongEnd(MpvPlayer::EndReason reason, bool continues, const QString &nextId);
    /// The player plays the song of the next row already. Move the queue to it and load nothing.
    void followPlayer();
    void handleQueueSongChanged();
    void handleFileLoaded();
    void handlePlayerPosition(double seconds);
    void handlePlayerDuration(std::optional<double> seconds);
    void setPosition(qint64 positionMs);
    void setActive(bool active);
    void setWantPlaying(bool wantPlaying);
    void updateHasNext();
    void updateLoading();
    QList<QMetaObject::Connection> connectPlayer(MpvPlayer *player);
    void applyVolumes();
    bool canCrossfade() const;
    void maybeStartCrossfade(qint64 positionMs);
    bool startCrossfade(qint64 fadeMs);
    void onCrossfadeTick();
    void endCrossfade();

    MpvPlayer *m_primary;
    MpvPlayer *m_secondary = nullptr;
    MpvPlayer *m_activePlayer;
    QList<QMetaObject::Connection> m_secondaryConnections;
    PlayQueueModel *m_queue;
    TransportDelegate *m_delegate = nullptr;
    bool m_externalSequencing = false;
    std::optional<Song> m_upcoming; ///< External sequencing: the song after the current song.
    QString m_followedSongId; ///< External sequencing: the song that the player plays already. A change of the queue to it loads nothing.
    QString m_lastPlayerError; ///< The last error text of the player, for songFailed().
    StreamUrlProvider m_streamUrl;
    LocalFileProvider m_localFile;
    SeekUrlProvider m_seekUrl;
    StreamTraceProvider m_streamTrace;

    bool m_active = false; ///< A song is loaded or loading in the player.
    bool m_wantPlaying = false;
    qint64 m_positionMs = 0;
    qint64 m_durationMs = 0;
    qint64 m_pendingSeekMs = 0; ///< A position to seek to when the song has loaded.
    bool m_loadedLocal = false; ///< The file of the player is a local file.
    qint64 m_offsetMs = 0; ///< The time in the song at which the stream of the player begins. 0 for a stream of the whole song.
    int m_consecutiveErrors = 0;
    int m_repeatsDone = 0; ///< The repeats of the current song so far, for the repeat mode "one song".
    bool m_waitingForSongs = false; ///< The signal moreSongsNeeded() is out and has no answer.
    int m_volume = 100;
    double m_volumeScale = 1.0;
    bool m_muted = false;
    int m_crossfadeSeconds = 0;
    bool m_crossfading = false;
    MpvPlayer *m_outgoingPlayer = nullptr;
    qint64 m_crossfadeDurationMs = 0;
    qint64 m_crossfadeElapsedMs = 0;
    QElapsedTimer m_crossfadeStepClock;
    QTimer m_crossfadeTimer;
    /// Send the speed and the pitch correction that count now to the player: the values of the user, or the values of the group.
    void applyEngineSpeed();
    double m_speed = 1.0; ///< The speed of the user.
    bool m_pitchCorrection = true; ///< The choice of the user.
    double m_syncSpeed = 1.0; ///< The speed of the group in the external sequencing.
    double m_engineSpeed = 1.0; ///< The speed that the player has.
    bool m_enginePitchCorrection = true; ///< The pitch correction that the player has.
    bool m_hasNext = false;
    bool m_wasLoading = false;
    ReplayGainSettings m_replayGain;
    QString m_prefetchedSongId; ///< The id of the song that is the next file of the player. Empty when there is none.
    double m_prefetchedGainDb = 0.0; ///< The gain of that file. 0 when there is none.
    bool m_prefetchedLocal = false; ///< That file is a local file.
    bool m_prefetchLocked = false; ///< A change of the queue is under way. updatePrefetch() waits until it is done.
    bool m_followingPlayer = false; ///< The queue moves to the song that the player plays already.
};
} // namespace Araeplay
