// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/discord/presenceobserver.h"

#include <KSharedConfig>

#include <QObject>
#include <QString>

#include <optional>

namespace Araeplay
{
class PlaybackController;
class Session;

/// The settings page "Discord" and the Rich Presence of Discord (see PresenceObserver).
///
/// The object stores the settings in the group "Discord" of the configuration file, gives them to the observer, and tells the page the state of
/// the connection. The feature is off by default and has no application ID by default. The switch cannot go on without a valid ID. While it is off,
/// the application makes no connection to Discord.
class DiscordController : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool enabled READ enabled WRITE setEnabled NOTIFY changed)
    /// True when the application ID is valid, so that the switch can go on.
    Q_PROPERTY(bool canEnable READ canEnable NOTIFY changed)
    Q_PROPERTY(QString applicationId READ applicationId WRITE setApplicationId NOTIFY changed)
    Q_PROPERTY(QString largeImageKey READ largeImageKey WRITE setLargeImageKey NOTIFY changed)
    Q_PROPERTY(QString smallImageKey READ smallImageKey WRITE setSmallImageKey NOTIFY changed)
    Q_PROPERTY(QString playingDetails READ playingDetails WRITE setPlayingDetails NOTIFY changed)
    Q_PROPERTY(QString playingState READ playingState WRITE setPlayingState NOTIFY changed)
    Q_PROPERTY(QString playingLargeText READ playingLargeText WRITE setPlayingLargeText NOTIFY changed)
    Q_PROPERTY(QString pausedDetails READ pausedDetails WRITE setPausedDetails NOTIFY changed)
    Q_PROPERTY(QString pausedState READ pausedState WRITE setPausedState NOTIFY changed)
    Q_PROPERTY(QString pausedLargeText READ pausedLargeText WRITE setPausedLargeText NOTIFY changed)
    Q_PROPERTY(QString pausedSmallText READ pausedSmallText WRITE setPausedSmallText NOTIFY changed)
    Q_PROPERTY(bool showTimer READ showTimer WRITE setShowTimer NOTIFY changed)
    /// A PresenceTimer: 0 elapsed time, 1 remaining time, 2 bar.
    Q_PROPERTY(int timer READ timer WRITE setTimer NOTIFY changed)
    /// A PresenceStatusText: 0 name of the application, 1 state line, 2 details line.
    Q_PROPERTY(int statusDisplay READ statusDisplay WRITE setStatusDisplay NOTIFY changed)
    /// The state of the connection, a DiscordClient::State: 0 off, 1 not found, 2 connecting, 3 connected, 4 rejected.
    Q_PROPERTY(int connectionState READ connectionState NOTIFY connectionStateChanged)
    /// A number that changes when the song of the previews changes. A binding that reads it shows the new previews.
    Q_PROPERTY(int previewRevision READ previewRevision NOTIFY previewChanged)

public:
    /// The controller and the configuration must outlive the object.
    DiscordController(PlaybackController *playback, KSharedConfig::Ptr config, QObject *parent = nullptr);

    const PresenceSettings &settings() const
    {
        return m_observer.settings();
    }
    PresenceObserver *observer()
    {
        return &m_observer;
    }

    bool enabled() const
    {
        return settings().enabled;
    }
    /// Turning on has no effect while canEnable() is false.
    void setEnabled(bool enabled);
    bool canEnable() const
    {
        return settings().canEnable();
    }
    QString applicationId() const
    {
        return settings().applicationId;
    }
    /// Spaces at the ends are removed. An ID that is not valid switches the feature off.
    void setApplicationId(const QString &id);
    QString largeImageKey() const
    {
        return settings().largeImageKey;
    }
    void setLargeImageKey(const QString &key);
    QString smallImageKey() const
    {
        return settings().smallImageKey;
    }
    void setSmallImageKey(const QString &key);
    QString playingDetails() const
    {
        return settings().playing.details;
    }
    void setPlayingDetails(const QString &text);
    QString playingState() const
    {
        return settings().playing.state;
    }
    void setPlayingState(const QString &text);
    QString playingLargeText() const
    {
        return settings().playing.largeImageText;
    }
    void setPlayingLargeText(const QString &text);
    QString pausedDetails() const
    {
        return settings().paused.details;
    }
    void setPausedDetails(const QString &text);
    QString pausedState() const
    {
        return settings().paused.state;
    }
    void setPausedState(const QString &text);
    QString pausedLargeText() const
    {
        return settings().paused.largeImageText;
    }
    void setPausedLargeText(const QString &text);
    QString pausedSmallText() const
    {
        return settings().paused.smallImageText;
    }
    void setPausedSmallText(const QString &text);
    bool showTimer() const
    {
        return settings().showTimer;
    }
    void setShowTimer(bool show);
    int timer() const
    {
        return static_cast<int>(settings().timer);
    }
    void setTimer(int timer);
    int statusDisplay() const
    {
        return static_cast<int>(settings().statusText);
    }
    void setStatusDisplay(int statusText);
    int connectionState() const
    {
        return static_cast<int>(m_observer.client()->state());
    }

    /// Take the first song of the library from the session, for the previews when no song is loaded.
    /// The session must outlive the object.
    void bindSession(Session *session);
    int previewRevision() const
    {
        return m_previewRevision;
    }
    /// What a template gives for the song of the previews, with the code of the real activity. The song is, in this order: the song that the
    /// player holds (it plays now, or it played last, or the application restored it), the first song of the library, none. Without a song,
    /// the placeholders stay in the text. An empty text means that the field is not sent.
    Q_INVOKABLE QString preview(const QString &text) const;
    /// Set the texts, the image keys, and the timer options to their defaults. The switch and the application ID stay.
    Q_INVOKABLE void resetToDefaults();

    /// Remove the activity and close the connection. The application calls this when it quits.
    void shutdown();

Q_SIGNALS:
    void changed();
    void connectionStateChanged();
    void previewChanged();

private:
    /// Use new settings: keep them in the configuration, give them to the observer, and tell the page.
    void apply(const PresenceSettings &settings);
    void store() const;
    /// Read the first song of the library again.
    void readLibrarySong();
    void changePreview();

    Session *m_session = nullptr;
    std::optional<TrackInfo> m_librarySong;
    int m_previewRevision = 0;
    KSharedConfig::Ptr m_config;
    PresenceObserver m_observer;
};
} // namespace Araeplay
