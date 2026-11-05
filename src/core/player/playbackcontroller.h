// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/player/mpvplayer.h"
#include "core/queue/playqueuemodel.h"

#include <QObject>
#include <QVariant>

#include <functional>

namespace Araeplay
{
/// Plays the songs of a play queue through an MpvPlayer.
///
/// The controller loads the current song of the queue into the player. It moves to the next song when a
/// song ends, and it follows the shuffle and repeat modes of the queue. Its state is what the user sees:
/// "playing" is the wish of the user, and "loading" tells that the player has no audio yet.
///
/// The controller does not know the network. The application sets a function that gives the address of
/// a song. The controller never logs the address, because it holds the login token.
///
/// The player and the queue must outlive the controller. The player must be initialized.
/// A song that cannot play is skipped. The controller stops when the queue has no song that plays.
/// Gapless playback is not built: the next song loads when the current song has ended.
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
    Q_PROPERTY(QVariant currentSong READ currentSongVariant NOTIFY currentSongChanged)
    Q_PROPERTY(qint64 positionMs READ positionMs NOTIFY positionChanged)
    /// The length of the current song. Until the player knows it, this is the length that the server gave.
    Q_PROPERTY(qint64 durationMs READ durationMs NOTIFY durationChanged)
    /// The volume from 0 to 100.
    Q_PROPERTY(int volume READ volume WRITE setVolume NOTIFY volumeChanged)

public:
    /// Gives the address of a song for the player. An empty address means that no song can play, for example
    /// because no server is set up.
    using StreamUrlProvider = std::function<QString(const Song &)>;

    /// A song that plays longer than this restarts when the user goes to the previous song.
    static constexpr qint64 kRestartThresholdMs = 3000;

    PlaybackController(MpvPlayer *player, PlayQueueModel *queue, QObject *parent = nullptr);

    void setStreamUrlProvider(StreamUrlProvider provider);

    bool isPlaying() const
    {
        return m_active && m_wantPlaying;
    }
    bool isLoading() const
    {
        return m_active && m_player->state() == PlaybackState::Loading;
    }
    bool hasSong() const
    {
        return m_queue->currentIndex() >= 0;
    }
    bool hasNext() const
    {
        return m_hasNext;
    }
    QVariant currentSongVariant() const;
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

    PlayQueueModel *queue() const
    {
        return m_queue;
    }

    /// Start the current song, or continue after a pause.
    Q_INVOKABLE void play();
    Q_INVOKABLE void pause();
    Q_INVOKABLE void togglePlayPause();
    /// Stop the audio and go to the start of the current song. The queue stays.
    Q_INVOKABLE void stop();
    Q_INVOKABLE void next();
    /// Go to the start of the current song when it has played longer than kRestartThresholdMs. Else go to the previous song.
    Q_INVOKABLE void previous();
    Q_INVOKABLE void seek(qint64 positionMs);
    /// Make a row of the queue the current song and play it from the start.
    Q_INVOKABLE void playIndex(int row);

    /// Replace the queue and play from the song in "startRow".
    void playSongs(const QList<Song> &songs, int startRow = 0);
    /// Replace the queue and make a song current, without audio. A play command then continues at the position.
    void restore(const QList<Song> &songs, int currentRow, qint64 positionMs);

Q_SIGNALS:
    void playingChanged();
    void loadingChanged();
    void currentSongChanged();
    void hasNextChanged();
    void positionChanged();
    void durationChanged();
    void volumeChanged();
    /// A song cannot play. The text is in English and can hold details of the player. It holds no login token.
    void errorOccurred(const QString &message);

private:
    /// Load the current song of the queue into the player.
    void loadCurrent();
    /// Stop the audio and clear the wish to play.
    void halt();
    /// Go to the row that the queue gives as next or previous. "forward" selects the direction.
    void step(bool forward);
    void handleSongEnded(MpvPlayer::EndReason reason);
    void handleQueueSongChanged();
    void handleFileLoaded();
    void handlePlayerPosition(double seconds);
    void handlePlayerDuration(std::optional<double> seconds);
    void setPosition(qint64 positionMs);
    void setActive(bool active);
    void setWantPlaying(bool wantPlaying);
    void updateHasNext();

    MpvPlayer *m_player;
    PlayQueueModel *m_queue;
    StreamUrlProvider m_streamUrl;

    bool m_active = false; ///< A song is loaded or loading in the player.
    bool m_wantPlaying = false;
    qint64 m_positionMs = 0;
    qint64 m_durationMs = 0;
    qint64 m_pendingSeekMs = 0; ///< A position to seek to when the song has loaded.
    int m_consecutiveErrors = 0;
    int m_volume = 100;
    bool m_hasNext = false;
    bool m_wasLoading = false;
};
} // namespace Araeplay
