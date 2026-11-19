// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/sortspec.h"
#include "core/offline/offlinesettings.h"
#include "core/player/playbackcontroller.h"
#include "ui/glue/equalizer.h"
#include "ui/glue/replaygain.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/scrobbler.h"

#include <KConfigGroup>
#include <KSharedConfig>

#include <QObject>
#include <QPoint>
#include <QString>
#include <QTimer>

#include <array>

namespace Araeplay
{
class GroupPlayback;
class Playback;

/// The settings that the application remembers between runs: the side panel, the playback settings
/// (volume, shuffle, repeat, and the play modes), the state of the mini player, and the options of the settings window. Each change is written to the file at once.
class AppSettings : public QObject
{
    Q_OBJECT
    /// The side panel on the right of the window is open.
    Q_PROPERTY(bool sidePanelVisible READ sidePanelVisible WRITE setSidePanelVisible NOTIFY sidePanelVisibleChanged)
    /// The id of the module that the side panel shows. Empty when the user did not select a module.
    Q_PROPERTY(QString sidePanelModule READ sidePanelModule WRITE setSidePanelModule NOTIFY sidePanelModuleChanged)
    /// The queue shows the clock time at which each song starts, and not the length of each song. A state of the queue view.
    Q_PROPERTY(bool queueClockTimes READ queueClockTimes WRITE setQueueClockTimes NOTIFY queueClockTimesChanged)
    /// Closing the main window hides it to the system tray and the playback goes on. Off by default: closing the window quits.
    /// The option has an effect only when a system tray is there (see CloseToTray).
    Q_PROPERTY(bool closeToTray READ closeToTray WRITE setCloseToTray NOTIFY closeToTrayChanged)
    /// Show the artist images of the server. When this is off, no request for an artist image is made. Off by default.
    Q_PROPERTY(bool artistImages READ artistImages WRITE setArtistImages NOTIFY artistImagesChanged)
    /// Show the biography and the similar artists on the page of an artist. The server may fetch them from outside services, so this is
    /// off by default. When it is off, no request for artist info is made (see ArtistInfoSource). It is independent of artistImages.
    Q_PROPERTY(bool artistInfo READ artistInfo WRITE setArtistInfo NOTIFY artistInfoChanged)
    /// The colours of the windows come from the cover of the song that plays (see DynamicTheme). Off by default: the application uses the colours of the system.
    Q_PROPERTY(bool dynamicTheme READ dynamicTheme WRITE setDynamicTheme NOTIFY dynamicThemeChanged)
    /// A notification of the desktop shows each new song while the main window is not active. On by default.
    /// Errors always send a notification, also when this option is off (see Notifier).
    Q_PROPERTY(bool notifyOnSongChange READ notifyOnSongChange WRITE setNotifyOnSongChange NOTIFY notifyOnSongChangeChanged)
    Q_PROPERTY(bool notifyGroupEvents READ notifyGroupEvents WRITE setNotifyGroupEvents NOTIFY notifyGroupEventsChanged)
    /// The sort order that the user chose for each kind of list. An empty field means that the user chose nothing: each list then uses its default order.
    /// A list shows the saved order only when the field fits the list (see effectiveSort()).
    Q_PROPERTY(Araeplay::SortSpec albumsSort READ albumsSort WRITE setAlbumsSort NOTIFY albumsSortChanged)
    Q_PROPERTY(Araeplay::SortSpec artistsSort READ artistsSort WRITE setArtistsSort NOTIFY artistsSortChanged)
    Q_PROPERTY(Araeplay::SortSpec songsSort READ songsSort WRITE setSongsSort NOTIFY songsSortChanged)
    Q_PROPERTY(Araeplay::SortSpec playlistsSort READ playlistsSort WRITE setPlaylistsSort NOTIFY playlistsSortChanged)
    Q_PROPERTY(Araeplay::SortSpec historySort READ historySort WRITE setHistorySort NOTIFY historySortChanged)

    /// The mini player is on the screen. The application shows it again at the next start when this is true.
    Q_PROPERTY(bool miniPlayerOpen READ miniPlayerOpen WRITE setMiniPlayerOpen NOTIFY miniPlayerOpenChanged)
    /// The mini player stays above the other windows. Off by default. The desktop can ignore it (Wayland).
    Q_PROPERTY(bool miniPlayerKeepOnTop READ miniPlayerKeepOnTop WRITE setMiniPlayerKeepOnTop NOTIFY miniPlayerKeepOnTopChanged)
    /// The width of the mini player in logical pixels. 0 means that the user did not set a width.
    Q_PROPERTY(int miniPlayerWidth READ miniPlayerWidth WRITE setMiniPlayerWidth NOTIFY miniPlayerWidthChanged)
    /// The position of the mini player on the screen. It is stored only when the platform lets the application know and set
    /// the position (X11). miniPlayerHasPosition is false until the user moved the window once.
    Q_PROPERTY(QPoint miniPlayerPosition READ miniPlayerPosition WRITE setMiniPlayerPosition NOTIFY miniPlayerPositionChanged)
    Q_PROPERTY(bool miniPlayerHasPosition READ miniPlayerHasPosition NOTIFY miniPlayerPositionChanged)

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
    bool queueClockTimes() const
    {
        return m_queueClockTimes;
    }
    void setQueueClockTimes(bool enabled);
    bool closeToTray() const
    {
        return m_closeToTray;
    }
    void setCloseToTray(bool enabled);
    bool artistImages() const
    {
        return m_artistImages;
    }
    void setArtistImages(bool enabled);
    bool artistInfo() const
    {
        return m_artistInfo;
    }
    void setArtistInfo(bool enabled);
    bool dynamicTheme() const
    {
        return m_dynamicTheme;
    }
    void setDynamicTheme(bool enabled);
    bool notifyOnSongChange() const
    {
        return m_notifyOnSongChange;
    }
    void setNotifyOnSongChange(bool enabled);
    bool notifyGroupEvents() const
    {
        return m_notifyGroupEvents;
    }
    void setNotifyGroupEvents(bool enabled);
    SortSpec albumsSort() const
    {
        return m_sorts[static_cast<int>(SortList::Albums)];
    }
    void setAlbumsSort(const SortSpec &sort)
    {
        setSort(SortList::Albums, sort);
    }
    SortSpec artistsSort() const
    {
        return m_sorts[static_cast<int>(SortList::Artists)];
    }
    void setArtistsSort(const SortSpec &sort)
    {
        setSort(SortList::Artists, sort);
    }
    SortSpec songsSort() const
    {
        return m_sorts[static_cast<int>(SortList::Songs)];
    }
    void setSongsSort(const SortSpec &sort)
    {
        setSort(SortList::Songs, sort);
    }
    SortSpec playlistsSort() const
    {
        return m_sorts[static_cast<int>(SortList::Playlists)];
    }
    void setPlaylistsSort(const SortSpec &sort)
    {
        setSort(SortList::Playlists, sort);
    }
    SortSpec historySort() const
    {
        return m_sorts[static_cast<int>(SortList::History)];
    }
    void setHistorySort(const SortSpec &sort)
    {
        setSort(SortList::History, sort);
    }
    bool miniPlayerOpen() const
    {
        return m_miniPlayerOpen;
    }
    void setMiniPlayerOpen(bool open);
    bool miniPlayerKeepOnTop() const
    {
        return m_miniPlayerKeepOnTop;
    }
    void setMiniPlayerKeepOnTop(bool enabled);
    int miniPlayerWidth() const
    {
        return m_miniPlayerWidth;
    }
    void setMiniPlayerWidth(int width);
    QPoint miniPlayerPosition() const
    {
        return m_miniPlayerPosition;
    }
    bool miniPlayerHasPosition() const
    {
        return m_miniPlayerHasPosition;
    }
    void setMiniPlayerPosition(const QPoint &position);

    /// Set the volume, the speed, the pitch correction, the shuffle switch, the repeat mode, and the play modes of a controller to the stored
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

    /// Set "Look up missing lyrics on lrclib.net" (off by default) to the stored value, and store each later change at once.
    /// The object must outlive the object of the settings.
    void bindLyrics(LyricsController *lyrics);

    /// Set the maximum streaming bit rate to the stored value (0, the original file, by default) and the crossfade time (0 by default),
    /// and store each later change at once. A stored bit rate that is not allowed gives the default. The object must outlive the object of the settings.
    void bindStreaming(Playback *playback);

    /// Set "restore the queue" (on by default) and the write interval of the queue to the stored values, and store each later change at once.
    /// A stored interval that is not allowed gives the default.
    /// The object must outlive the object of the settings.
    void bindQueue(Playback *playback);

    /// Set the latency offset of the audio device for group playing to the stored value (0 by default), and store each later change
    /// at once. The offset belongs to the device. The object must outlive the object of the settings.
    void bindGroup(GroupPlayback *group);

    /// The settings of the offline cache: the folder, the quality, and the flag that the user has chosen the folder.
    /// A stored value that is not valid gives the default. A new value is written at once.
    OfflineSettings offlineSettings() const;
    void setOfflineSettings(const OfflineSettings &settings);
    /// The choice of the user for offline mode. It stays until the user changes it.
    bool manualOffline() const;
    void setManualOffline(bool manual);

    /// The saved width of a resizable column in logical pixels. Each column has its own name. 0 means that the user did not set a width:
    /// the column has its default width. The window clamps a width to the space that it has. The clamp does not change the saved value.
    Q_INVOKABLE int columnWidth(const QString &name) const;
    /// Save the width of a column. A width of 0 or less removes the saved width. An empty name does nothing.
    Q_INVOKABLE void setColumnWidth(const QString &name, int width);

    /// Set the options of a page back to the default values. The object that the page needs must be bound before.
    /// General: restore the queue and close to tray. Playback: scrobbling, the lookup on lrclib.net, the notification for a new song, and the write interval of the queue. Audio: the streaming bit rate, crossfade, and ReplayGain.
    Q_INVOKABLE void resetGeneral();
    Q_INVOKABLE void resetPlayback();
    Q_INVOKABLE void resetAudio();

Q_SIGNALS:
    void sidePanelVisibleChanged();
    void sidePanelModuleChanged();
    /// The saved width of the column with this name changed.
    void columnWidthChanged(const QString &name);
    void closeToTrayChanged();
    void artistImagesChanged();
    void artistInfoChanged();
    void dynamicThemeChanged();
    void notifyOnSongChangeChanged();
    void queueClockTimesChanged();
    void notifyGroupEventsChanged();
    void albumsSortChanged();
    void artistsSortChanged();
    void songsSortChanged();
    void playlistsSortChanged();
    void historySortChanged();
    void miniPlayerOpenChanged();
    void miniPlayerKeepOnTopChanged();
    void miniPlayerWidthChanged();
    void miniPlayerPositionChanged();
    void offlineSettingsChanged();

private:
    /// Keep a sort order, write it at once, and send the signal of its list.
    void setSort(SortList list, const SortSpec &sort);
    /// Write the values and the user presets of the equalizer to the file.
    void writeEqualizer();
    void writeReplayGain();
    /// Write the audio options that changed since the last write.
    void writePending();

    KSharedConfig::Ptr m_config;
    KConfigGroup m_sidePanel;
    bool m_sidePanelVisible;
    QString m_sidePanelModule;
    bool m_queueClockTimes;
    bool m_closeToTray;
    bool m_artistImages;
    bool m_artistInfo;
    bool m_dynamicTheme;
    bool m_notifyOnSongChange;
    bool m_notifyGroupEvents;
    std::array<SortSpec, 5> m_sorts; ///< Indexed by SortList.
    bool m_miniPlayerOpen;
    bool m_miniPlayerKeepOnTop;
    int m_miniPlayerWidth;
    QPoint m_miniPlayerPosition;
    bool m_miniPlayerHasPosition;
    Equalizer *m_equalizer = nullptr;
    Playback *m_playback = nullptr;
    Scrobbler *m_scrobbler = nullptr;
    LyricsController *m_lyrics = nullptr;
    ReplayGain *m_replayGain = nullptr;
    QTimer m_writeTimer;
    bool m_equalizerPending = false;
    bool m_replayGainPending = false;
};
} // namespace Araeplay
