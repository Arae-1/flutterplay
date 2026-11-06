// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/playbackcontroller.h"
#include "ui/glue/equalizer.h"
#include "ui/glue/replaygain.h"
#include "ui/glue/scrobbler.h"

#include <KConfigGroup>
#include <KSharedConfig>

#include <QObject>
#include <QString>
#include <QTimer>

namespace Araeplay
{
class Playback;

/// The settings that the application remembers between runs: the side panel, the playback settings
/// (volume, shuffle, repeat, and the play modes), and the options of the settings window. Each change is written to the file at once.
class AppSettings : public QObject
{
    Q_OBJECT
    /// The side panel on the right of the window is open.
    Q_PROPERTY(bool sidePanelVisible READ sidePanelVisible WRITE setSidePanelVisible NOTIFY sidePanelVisibleChanged)
    /// The id of the module that the side panel shows. Empty when the user did not select a module.
    Q_PROPERTY(QString sidePanelModule READ sidePanelModule WRITE setSidePanelModule NOTIFY sidePanelModuleChanged)
    /// Closing the main window hides it to the system tray and the playback goes on. Off by default: closing the window quits.
    /// The option has an effect only when a system tray is there (see CloseToTray).
    Q_PROPERTY(bool closeToTray READ closeToTray WRITE setCloseToTray NOTIFY closeToTrayChanged)
    /// A notification of the desktop shows each new song while the main window is not active. On by default.
    /// Errors always send a notification, also when this option is off (see Notifier).
    Q_PROPERTY(bool notifyOnSongChange READ notifyOnSongChange WRITE setNotifyOnSongChange NOTIFY notifyOnSongChangeChanged)

public:
    /// The settings are in the file of "config".
    explicit AppSettings(KSharedConfig::Ptr config, QObject *parent = nullptr);
    ~AppSettings() override;

    bool sidePanelVisible() const
    {
        return m_sidePanelVisible;
    }
    void setSidePanelVisible(bool visible);
    QString sidePanelModule() const
    {
        return m_sidePanelModule;
    }
    void setSidePanelModule(const QString &id);
    bool closeToTray() const
    {
        return m_closeToTray;
    }
    void setCloseToTray(bool enabled);
    bool notifyOnSongChange() const
    {
        return m_notifyOnSongChange;
    }
    void setNotifyOnSongChange(bool enabled);

    /// Set the volume, the shuffle switch, the repeat mode, and the play modes of a controller to the stored
    /// values, and store each later change. The controller must outlive the object.
    /// The repeat mode "one song" is not stored, because it clears itself. "Stop after the current song"
    /// is not stored either.
    void bindPlayback(PlaybackController *controller);

    /// Set the values and the user presets of an equalizer to the stored values, and store each later change.
    /// The file gets the values a short time after the last change, so that a slider does not write the file at every step.
    /// The equalizer must outlive the object.
    void bindEqualizer(Equalizer *equalizer);

    /// Set the ReplayGain options to the stored values, and store each later change like bindEqualizer() does.
    /// The object must outlive the object of the settings.
    void bindReplayGain(ReplayGain *replayGain);

    /// Set the switches "Scrobble plays" (on by default) and the private mode (off by default) to the stored values, and store
    /// each later change at once. The object must outlive the object of the settings.
    void bindScrobbler(Scrobbler *scrobbler);

    /// Set the maximum streaming bit rate to the stored value (0, the original file, by default), and store each later change at once.
    /// A stored value that is not allowed gives the default. The object must outlive the object of the settings.
    void bindStreaming(Playback *playback);

    /// Set "restore the queue" (on by default) and the write interval of the queue to the stored values, and store each later change at once.
    /// A stored interval that is not allowed gives the default.
    /// The object must outlive the object of the settings.
    void bindQueue(Playback *playback);

    /// Set the options of a page back to the default values. The object that the page needs must be bound before.
    /// General: restore the queue and close to tray. Playback: scrobbling, the notification for a new song, and the write interval of the queue. Audio: the streaming bit rate and ReplayGain.
    Q_INVOKABLE void resetGeneral();
    Q_INVOKABLE void resetPlayback();
    Q_INVOKABLE void resetAudio();

Q_SIGNALS:
    void sidePanelVisibleChanged();
    void sidePanelModuleChanged();
    void closeToTrayChanged();
    void notifyOnSongChangeChanged();

private:
    /// Write the values and the user presets of the equalizer to the file.
    void writeEqualizer();
    void writeReplayGain();
    /// Write the audio options that changed since the last write.
    void writePending();

    KSharedConfig::Ptr m_config;
    KConfigGroup m_sidePanel;
    bool m_sidePanelVisible;
    QString m_sidePanelModule;
    bool m_closeToTray;
    bool m_notifyOnSongChange;
    Equalizer *m_equalizer = nullptr;
    Playback *m_playback = nullptr;
    Scrobbler *m_scrobbler = nullptr;
    ReplayGain *m_replayGain = nullptr;
    QTimer m_writeTimer;
    bool m_equalizerPending = false;
    bool m_replayGainPending = false;
};
} // namespace Araeplay
