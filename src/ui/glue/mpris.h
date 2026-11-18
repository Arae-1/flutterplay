// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>
#include <QTimer>
#include <QVariantMap>

namespace Araeplay
{
class Playback;
class PlaybackController;
class PlayQueueModel;
class Session;

/// The state and the commands of the media player interface MPRIS 2, without D-Bus.
///
/// The object follows the playback controller and the play queue. It gives the values of the properties of
/// org.mpris.MediaPlayer2.Player in the types of the specification, and it runs the commands that a client sends.
/// MprisExporter (mprisexporter.h) puts the object on the session bus.
///
/// Changes come in a batch: all changes of one pass of the event loop give one signal propertiesChanged() that holds
/// only the properties with a new value. The position is not a property of the batch. A client reads it with position(),
/// and it gets seeked() when the position jumps.
class Mpris : public QObject
{
    Q_OBJECT

public:
    /// The playback must outlive the object. The session gives the cover art. It must outlive the object, too.
    Mpris(Playback *playback, Session *session, QObject *parent = nullptr);

    /// The track id when no song is current. The specification defines this path.
    static QString noTrackPath();
    /// The path of a track id in the form that the specification requires (a valid D-Bus object path).
    static QString trackPath(quint64 entryId);

    QString playbackStatus() const; ///< "Playing", "Paused", or "Stopped".
    QString loopStatus() const; ///< "None", "Track", or "Playlist".
    bool shuffle() const;
    /// The metadata of the current song. It has mpris:trackid (a QDBusObjectPath) for each state of the player.
    QVariantMap metadata() const;
    double volume() const; ///< From 0 to 1.
    /// The playback speed. It is 1 while the speed is locked by a group. The limits are 1 and 1 then.
    double rate() const;
    double minimumRate() const;
    double maximumRate() const;
    qint64 position() const; ///< In microseconds. The logical position of the controller.
    bool canGoNext() const;
    bool canGoPrevious() const;
    bool canPlay() const;
    bool canPause() const;
    bool canSeek() const;

    /// A value that is not allowed does nothing.
    void setLoopStatus(const QString &status);
    void setShuffle(bool shuffle);
    /// A value below 0 gives 0. A value above 1 gives 1.
    void setVolume(double volume);
    /// A value outside of the limits goes to the nearest limit. The call does nothing while a group locks the speed.
    void setRate(double rate);

    void next();
    void previous();
    void pause();
    void playPause();
    void stop();
    void play();
    /// Move the position by "offsetUs" microseconds. A target before the start gives the start. A target after the end
    /// goes to the next song.
    void seek(qint64 offsetUs);
    /// Set the position when "trackPath" is the path of the current song and the position is inside the song.
    /// Else the call does nothing.
    void setPosition(const QString &trackPath, qint64 positionUs);

Q_SIGNALS:
    /// The properties of the Player interface with a new value. The keys are the names of the specification.
    void propertiesChanged(const QVariantMap &changed);
    /// The position changed in a way that a client cannot compute. The position is in microseconds.
    void seeked(qint64 positionUs);
    void raiseRequested();
    void quitRequested();

private:
    /// The values of all properties that send a change notice.
    QVariantMap snapshot() const;
    /// Start the batch. The notice comes from the event loop.
    void scheduleNotice();
    void sendNotice();
    /// The URL of the cover file of the current song, or an empty text when the file is not in the cache.
    QString coverUrl() const;
    /// Ask the cache for the cover of the current song, so that the next metadata holds its file.
    void fetchCover();

    PlaybackController *m_controller;
    PlayQueueModel *m_queue;
    Session *m_session;
    QTimer m_noticeTimer;
    QString m_coverRequestId; ///< The cover art id of the last cover request.
    QVariantMap m_sent; ///< The values that the last notice announced.
};
} // namespace Araeplay
