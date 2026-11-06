// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "ui/glue/notificationsender.h"

#include <QHash>
#include <QObject>
#include <QTimer>

#include <functional>
#include <memory>

namespace Araeplay
{
class Annotations;
class AppSettings;
class Playback;
class PlaybackController;
class Session;
class WindowState;

/// Sends the notifications of the desktop: one for each new song, and one for each error.
///
/// Song: when a play of another song than the last one begins, and the option "Notify on song change" is on, and no window of the
/// application is active (the main window, the mini player, and the settings window). The title is the title of the song. The text is "Artist - Album". The icon is the cover. There is no notification
/// when the queue is restored at the start, when the same song plays again (after a pause, a stop, or a repeat), or while the
/// playback is paused. A new notification replaces the one that is still there.
/// The cover comes from the cover cache, in the size that MPRIS uses, so that the cache holds one file for both. When the
/// cover is not in the cache, the notification waits for the download for at most kCoverWaitMs. Then it goes out without a cover.
/// A cover that comes later is not used.
///
/// Error: the object always sends a notification, also when the window is active and when the option is off. These errors are
/// connected: a song that cannot play (Playback::errorMessage()), a mark that failed (Annotations::errorMessage()), and a failed
/// read of the library from the server (Session::syncError()). The same error does not send a second notification within
/// kErrorIntervalMs.
class Notifier : public QObject
{
    Q_OBJECT

public:
    /// The time that a notification waits for a cover.
    static constexpr int kCoverWaitMs = 1000;
    /// The time in which the same error sends one notification only.
    static constexpr qint64 kErrorIntervalMs = 30'000;
    /// A function that gives the time in milliseconds. The values must only rise.
    using Clock = std::function<qint64()>;

    /// The objects, the settings, and the window state must outlive the object.
    Notifier(Playback *playback,
             Session *session,
             Annotations *annotations,
             const AppSettings *settings,
             const WindowState *window,
             std::unique_ptr<NotificationSender> sender,
             QObject *parent = nullptr);
    ~Notifier() override;

    /// Replace the clock for the limit of the errors. A test uses this.
    void setClock(Clock clock);

private:
    void handlePlayBegan(const Song &song);
    void sendSong(const Song &song, const QImage &cover);
    /// Send an error, unless the same error went out within kErrorIntervalMs.
    void reportError(const QString &title, const QString &message);

    Session *m_session;
    PlaybackController *m_controller;
    const AppSettings *m_settings;
    const WindowState *m_window;
    std::unique_ptr<NotificationSender> m_sender;
    Clock m_clock;
    QString m_lastSongId;
    quint64 m_songRequest = 0; ///< The number of the last song notification. A cover of an older number is dropped.
    Song m_pendingSong; ///< The song that waits for its cover.
    QTimer m_coverTimer;
    QHash<QString, qint64> m_errorTimes; ///< The time of the last notification of each error.
};
} // namespace Araeplay
