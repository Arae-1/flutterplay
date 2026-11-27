<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Feature parity: desktop app and Android app

This document lists the features of the desktop app and the state of each feature in the Android app.
It is an inventory, not a plan. The scope of version 1 is in [ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 1.

## How to read this document

Status values:

- **Done**: the Android app has the feature, with a user interface when the feature needs one.
- **Partial**: the Android app has a part of the feature. The notes say what is missing.
- **Missing**: the Android app does not have the feature.
- **N/A**: the feature does not apply to a phone, or the platform gives it in another way.

Where a feature is missing, the notes say if the Rust core has it, and if UniFFI exposes it.
UniFFI surface = `rust/crates/flutterplay-android/src/handle.rs` (`CoreHandle`) and the types in the same crate.
The core command list is `Command` in `rust/crates/flutterplay-core/src/types.rs`.

Paths of the desktop code are short. `qml/X` means `src/ui/qml/X.qml`. `desktop/X` means `rust/crates/flutterplay-desktop/src/X.rs`.
`logic/X` means `rust/crates/flutterplay-desktop-logic/src/X.rs`. `core/X` means `rust/crates/flutterplay-core/src/X.rs`.
Android paths are under `android/app/src/main/java/local/arae/flutterplay/`.

Version 1 of the Android app excluded these features on purpose: lyrics, group playing, equalizer, ReplayGain, crossfade,
download and offline UI, scrobble UI, radio, and bookmarks. A row with such a feature shows "Missing (excluded from version 1)".
The offline UI, lyrics, and ReplayGain are built since then (the rows say so).

## 1. Account and server

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Sign in with address, user name, password | `qml/SetupPage`, `core::Command::Connect` | Done | `ui/signin/SignInScreen.kt`, `CoreHandle.sign_in`. |
| Plain-HTTP warning and confirmation for each address | `qml/SetupPage`, `qml/ServerSettingsPage`, `Command::ConfirmPlainHttp`, `RevokePlainHttp` | Done | The sign-in screen confirms. Settings, Server shows the confirmation and removes it. |
| Local-network and TLS certificate checks | `flutterplay-api` | Done | `platform/TlsVerifier.kt`, `network/LocalNetwork.kt`, `network/PlainHttpInterceptor.kt`. |
| Password in the system secret store | `credentialstore.cpp`, `platform-linux/secret.rs` | Done | `data/KeystoreSecretStore.kt` (Android Keystore). |
| Remove the server and the cache | `qml/ServerSettingsPage`, `Command::ForgetServer` | Done | Settings, Server, Sign out. |
| Sign in again after a failure | `qml/ServerSettingsPage`, `Command::SignInAgain` | Partial | `CoreHandle.sign_in_again` exists. No Kotlin code calls it. The user signs out and signs in. |
| Several servers or profiles | `flutterplay-store/profile_store.rs` (table of profiles) | N/A | The desktop UI has one server too. No work is planned. |
| Library sync and "Sync now" | `qml/LibrarySettingsPage`, `qml/SyncStatusBar`, `Command::Refresh` | Partial | The core syncs after sign-in and shows `syncing`. The Home screen has pull to refresh, but only for the album rows. No "Sync now" for the whole library and no "last sync" time. `Command::Refresh` is not in UniFFI. |
| Server-side queue restore at start | `qml/GeneralSettingsPage`, `Command::SetRestoreQueue`, `core/queue_sync.rs` | Done | `AppSettings.restoreQueue`, `CoreHandle.set_restore_queue`, Settings, Playback. |
| Save interval of the queue to the server | `qml/PlaybackSettingsPage`, `Command::SetQueueWriteInterval` | Done | `AppSettings.queueWriteIntervalSeconds`, `CoreHandle.set_queue_write_interval`, Settings, Playback. |

## 2. Navigation and pages

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Home with album rows (recent, frequent, newest, random) | `qml/HomePage`, `qml/AlbumRow`, `logic/home_album_list.rs` | Done | `ui/home/HomeScreen.kt`. Rows and tiles can be turned on and off. "Recently added" is a section, and its page is `AlbumList(NEWEST)`. |
| Page of all albums of a Home row | `qml/HomePage` (titles open the sorted albums page) | Done | `Destination.AlbumList`. |
| Albums list with sort and filter | `qml/AlbumsPage`, `logic/sort_options.rs` | Done | `ui/lists/ListScreens.kt`, `ListFilter`, `sort_choices`. |
| Artists list | `qml/ArtistsPage`, `qml/ArtistList` | Done | |
| Songs list | `qml/SongsPage`, `qml/SongList` | Done | |
| Genres list and albums of a genre | `qml/GenresPage`, `qml/GenreList` | Done | `Destination.GenreAlbums`. Songs of a genre have no screen, but `ListFilter.genre` supports them. |
| Playlists list | `qml/PlaylistsPage` | Done | `PlaylistsScreen` has tabs for own playlists and shared playlists. |
| Favourites page (artists, albums, songs) | `qml/FavoritesPage` | Done | `ui/lists/FavouritesScreen.kt`. |
| Album detail page | `qml/AlbumsPage` (album mode) | Done | `ui/detail/AlbumDetailScreen.kt`. Shows discs and the favourite state of the album. |
| Artist detail page | `qml/AlbumsPage` (artist mode), `qml/ArtistHeader` | Partial | `ui/detail/ArtistDetailScreen.kt` shows the albums. It has no artist image, no biography, no similar artists. |
| Artist image | `qml/ArtistImage`, setting "Show artist images" | Missing | The core has the data (`artist_info`). Not in UniFFI. |
| Artist info (biography, Last.fm and MusicBrainz links, similar artists) | `qml/ArtistInfoSection`, `core::Core::artist_info`, `refresh_artist_info`, `desktop/artist_info_source.rs` | Missing | In the core. Not in UniFFI. |
| Alphabet index (fast scroller) on long lists | not on the desktop | Done | `ui/common/FastScrollbar.kt`, `CoreHandle.sections`. This is an Android addition. |
| Back and Home actions, history of pages | `qml/Main` (`goBack`, `goHome`), `qml/Navigation` | Done | Android back stack with Navigation 3 (`navigation/`). |
| Bottom bar with a choice of tabs | not on the desktop (sidebar) | Done | `navigation/BottomBar.kt`. This is an Android addition. |
| Play history page | `qml/HistoryPage`, `core::Core::play_history`, `Command::ClearPlays` | Missing | In the core. Not in UniFFI. |
| Statistics page | `qml/StatsPage`, `core::Core::listening_stats` | Missing | In the core. Not in UniFFI. |
| Bookmarks page | `qml/BookmarksPage`, `qml/BookmarkDialog`, `Command::CreateBookmark`, `DeleteBookmark`, `PlayBookmark` | Partly | The toggle "Available offline" in the album and playlist screens (offline O4). The song menu, the player sheet, and the state icons (offline O5). |
| Internet radio page | `qml/RadioPage`, `qml/RadioStationDialog`, `Command::PlayRadio`, `CreateRadioStation`, `UpdateRadioStation`, `DeleteRadioStation` | Missing (excluded from version 1) | In the core. Not in UniFFI. |
| Listen together (group playing) | `qml/GroupPage`, `qml/HostGroupDialog`, `qml/JoinGroupDialog`, `flutterplay-group*` crates | Done | `ui/group/GroupScreen.kt`, `ui/group/GroupSheets.kt`, `group/NsdGroupDiscovery.kt`, `CoreHandle.group_*`. Uses `NsdManager` for `_flutterplay._tcp` and `CLOCK_MONOTONIC_RAW`. |
| Resizable columns, side panel, sidebar | `qml/ResizableSidebar`, `qml/SidePanel`, `qml/PageColumnHandle` | N/A | Desktop layout. |
| Remember scroll position of a list | `qml/ScrollMemory`, `qml/ScrollPositions` | Partial | Compose keeps the list state while the screen stays in the back stack. It is not saved across process death. |

## 3. Search, sort, and filter

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Search for artists, albums, songs | `qml/SearchPage`, `qml/SearchBox`, `core::Core::search` | Done | `ui/search/SearchScreen.kt`, `CoreHandle.search`. 30 results of each kind. |
| Sort of the search results | `qml/SortBar` in `qml/SearchPage` | Missing | `CoreHandle.search` uses the default sort (`SortSpec::default()`). The core takes a sort. |
| Sort of each list (name, artist, year, date added, plays, rating, length) | `qml/SortBar`, `qml/SortControl`, `qml/SortState`, `logic/sort_spec` | Done | `ui/lists/ListFrame.kt`, `sort_choices`, `default_sort_order`, `effective_sort`. `AppSettings.sortOrders` keeps the sort of each list across restarts. |
| Filter a list by text | `qml/SongList` and others (search box in a page) | Done | `ListFilter.text`, `action_filter`. |
| Filter by starred only | `ListFilter.starred_only` | Done | Used by the Favourites screen. |
| Filter by genre, by artist, by album, by playlist | `LibraryQuery` | Done | In `ListFilter`. |
| Filter by year or by decade | no filter on the desktop (the sort has "Year") | N/A | Same as the desktop. Sort by year exists. |
| Show only items that are available offline | `LibraryQuery.playable_only`, `qml/OfflineBar` | Done | `ListFilter.playable_only` (offline O3). In offline mode all lists, the detail screens, "Play", and "Shuffle" set it through `CoreSession.visible` (O6). The Home lists and the search are filtered by the core. |
| Play count and rating as sort fields | `sort_options.rs` | Done | "Plays" and "Rating" in the sort choices. |
| Random songs and random albums | Home row "Discover", mode "Random songs" and "Random albums" in `qml/PlaybackModeButton` | Done | The random album row and list exist (`AlbumListKind.Random`). The shuffle styles "Random songs", "Random albums", and "Weighted" are in the overflow sheet, the sheet of the Queue screen, and Settings, Playback (play modes milestone). |

## 4. Playback

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Play, pause, previous, next, seek | `qml/TransportButtons`, `qml/SeekBar`, `Command::Pause`, `Resume`, `Next`, `Previous`, `Seek` | Done | `ui/player/PlayerScreen.kt`, `NowPlayingPill.kt`. |
| Stop | `Command::Stop`, MPRIS Stop | Partial | The notification has a Stop key that clears the queue (`PlaybackService.kt`). `Command::Stop` is not in UniFFI. |
| Volume | `Command::SetVolume`, `qml/NowPlayingBar` | N/A | The phone uses the hardware volume keys and the system volume. |
| Shuffle | `qml/PlaybackModeButton`, `Command::SetShuffle` | Done | `CoreHandle.set_shuffle`. |
| Shuffle style (random songs, random albums, weighted by rating and plays) | `Command::SetShuffleStyle`, `qml/PlaybackModeButton` | Done | `CoreHandle.set_shuffle_style`. The row "Shuffle style" (overflow sheet, Queue sheet, Settings) and a chip while the style is not "Random songs". The app keeps the style and sends it at each start. |
| Repeat (off, all, one) | `Command::SetRepeat` | Done | `CoreHandle.set_repeat`. |
| Repeat count | `Command::SetRepeatCount`, `qml/PlaybackModeButton` | Done | `CoreHandle.set_repeat_count`. The choices 1, 2, 3, 5, and 10 (as on the desktop). The row "Repeat count", a chip "Repeat 3x" while the repeat mode is "One", and the state text of the repeat key. |
| Stop after the current song | `Command::SetStopAfterCurrent` | Done | `CoreHandle.set_stop_after_current`. The row "Stop after song" and a chip that turns it off. The flag is not kept after a restart. The sleep timer mode "End of song" sets the same flag, so the switch is on while that timer waits. |
| Auto-continue with similar songs | `Command::SetAutoContinue`, `core/queue_filler.rs` | Done | `CoreHandle.set_auto_continue`. The row "Add similar at end" (overflow sheet, Queue sheet, Settings) and a chip. The core asks for the similar songs of the artist and takes random songs when there are none. |
| Playback speed | `qml/SpeedButton`, `Command::SetSpeed` | Done | Speed chip in the player (`PlayerScreen.kt`). |
| Pitch correction on and off | `Command::SetPitchCorrection` | Done | `CoreHandle.set_pitch_correction`. The switch is in Settings, Playback (the desktop has it in the speed popup). `ExoAudioPlayer` sets the pitch of `PlaybackParameters` (1 with the correction on, the speed with it off). |
| Gapless playback | `flutterplay-mpv`, `core::Core` (next track) | Done | `NextTrackSpec` and `ForeignAudioPlayer.set_next`, `ExoAudioPlayer.kt`. Not tested on a real device for this inventory. |
| Crossfade | `qml/AudioSettingsPage`, `Command::SetCrossfadeSeconds`, `Platform.secondary_player` | Missing (excluded from version 1) | `secondary_player` is `None` on Android. Not in UniFFI. |
| ReplayGain | `qml/AudioSettingsPage`, `Command::SetReplayGain`, `flutterplay-playback/replaygain.rs` | Done | Settings, Playback: mode (Off, Track, Album, Album in order else track), preamp, songs without data, and prevent clipping, as on the desktop. The core chooses the gain of each song and gives it to the player (`LoadSpec`, `NextTrackSpec`, `set_gain`). `GainAudioProcessor` applies it in the audio sink, also a gain above 0 dB. Default mode: Off. `ExoAudioPlayer` schedules a `PlayerMessage` at the start of the next item for gapless transitions. |
| Equalizer and presets | `qml/EqualizerModule`, `Command::SetEqualizer*`, `flutterplay-playback/equalizer.rs` | Missing (excluded from version 1) | In the core. Not in UniFFI. The Android player is Media3 ExoPlayer, so the core filter chain does not run on it. |
| Sleep timer (minutes, end of song, album, queue) | `qml/SleepTimerMenu`, `qml/SleepTimerDialog`, `Command::StartSleepTimer`, `StartSleepTimerAtEnd` | Done | `CoreHandle.start_sleep_timer`, menu in the player with "Sleep off", 15 to 90 minutes, "Custom…", "End of song", "End of album", and "End of queue". |
| Streaming quality limit (max bit rate) | `qml/AudioSettingsPage`, `Command::SetStreamQuality` | Done | One value for Wi-Fi and one for mobile data (`data/StreamQuality.kt`, `network/NetworkMeter.kt`). |
| Transcode format | `Command::SetStreamQuality` | Done | Server default, MP3, Opus. |
| Stream information (codec, bit rate, transcoded) | `qml/NowPlayingModule`, `Update::StreamInfo` | Done | Format chip in the player (`StreamView`). |
| Audio output device | not on the desktop (mpv chooses) | Done | `playback/OutputDevice.kt`, output chip. This is an Android addition. |
| Audio focus and "becoming noisy" pause | not on the desktop | Done | `ExoAudioPlayer.kt` (`handleAudioFocus`, `setHandleAudioBecomingNoisy`). |
| Seek hold (press and hold for a fast seek) | not on the desktop | Done | `data/SeekHold.kt`. |
| Visualiser | `qml/VisualiserStrip`, `qml/VisualiserSettingsPage`, `Command::SetAnalysisEnabled` | Done | `playback/AnalysisAudioProcessor.kt`, `playback/SpectrumAnalyzer.kt`, `playback/VisualiserController.kt`, `ui/player/VisualiserStrip.kt`, Settings, Now playing. The strip shows bars, waveform, or mirrored bars in `PlayerScreen.kt`. |
| Mini player window | `qml/MiniPlayerWindow` | N/A | The mini player pill replaces it (`ui/player/NowPlayingPill.kt`). |
| Playback error and skip notices | `Update::Notice`, `Command::DismissPlayerError` | Done | `PlayerView.error` shows the error. `CoreHandle.start` forwards `Update::Notice` (`SongsSkipped`, `NoSongCanPlay`) as `CoreUpdate.Notice`, and `NoticeHost` shows them. |
| Play similar songs | `qml/PlaySimilarMenuItem`, `Command::PlaySimilar`, `core/similar.rs` | Done | `CoreHandle.play_similar(song_id)`. "Play similar" is in the overflow sheet, the song menu, and the album menu. |
| Resume bookmark | `qml/BookmarksPage`, `Command::PlayBookmark` | Missing (excluded from version 1) | See the Bookmarks row. |

## 5. Queue

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Show the queue with the current song | `qml/QueueModule`, `qml/QueueList` | Done | `ui/player/QueueScreen.kt`. |
| Play a song of the queue | `Command::PlayIndex` | Done | `CoreHandle.play_index`. |
| Play next, add to the queue (song) | `qml/PlayMenu`, `Command::QueuePlayNext`, `QueueAppend` | Done | `CoreHandle.queue_play_next`, `queue_append`. |
| Play next, add to the queue (album, artist, playlist, any list) | `qml/AlbumMenu`, `qml/PlayMenu` | Done | `queue_list_next`, `queue_list_end`. Limit of 5000 songs for a list. |
| Remove from the queue | `Command::QueueRemove` | Done | |
| Reorder the queue | `Command::QueueMove`, `qml/QueueList` | Done | Move up, move down, and drag (`ui/player/QueueOrder.kt`). The desktop has no drag and drop (see ROADMAP.md). |
| Clear the queue | `Command::QueueClear` | Done | |
| Save the queue as a playlist | `qml/QueueModule` | Done | `playlist_create_from_queue`. |
| Share the queue as a code or as a file; load a code | `qml/QueueModule`, `qml/QueueImportDialog`, `flutterplay-queue/queuecode.rs`, `logic/queue_sharing.rs` | Missing | In the core (`Core::share_lookup`). Not in UniFFI. A phone share sheet is a fit. |
| Clock times in the queue ("show clock times") | `qml/QueueModule`, `queue_clock_times` | Done | `AppSettings.queueClockTimes` and the menu item "Show clock times" in `QueueScreen`. |
| Total length of the queue | `qml/QueueModule` | Done | "songs left" text in the queue header. |
| Up next order under shuffle | `Update::QueueOrder`, `PlayOrder` | Done | `CoreUpdate.UpNext`. |
| Queue sync with the server (save and restore) | `core/queue_sync.rs`, `desktop/write_queue.rs` | Done | The core does it. See the "Server-side queue restore" row for the missing settings. |
| Skip songs that cannot play offline (dim rows) | `qml/QueueList`, `Notice::SongsSkipped` | Missing (excluded from version 1) | Linked to the offline feature. |

## 6. Library actions on items

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Favourite a song | `qml/FavoriteButton`, `qml/HeartIcon`, `Command::Star`, `Unstar` | Done | `CoreHandle.set_favourite(MarkKind.SONG, ...)`. |
| Favourite an album | `qml/AlbumMenu` | Done | Album detail screen. |
| Favourite an artist | `qml/ArtistHeader` | Partial | `MarkKind` supports an artist. The artist detail screen has no favourite control. The Favourites screen lists starred artists. |
| Rating of a song (1 to 5 stars) | `qml/StarRating`, `Command::SetRating` | Done | In the player overflow sheet (`CoreHandle.set_rating`). Song rows show the rating when above zero. |
| Rating of an album or an artist | not on the desktop | N/A | Same as the desktop. |
| Play count display | sort "Plays"; `qml/StatsPage` | Done | Song rows show the play count when above zero. |
| Go to the album or the artist of a song | `qml/SongMenu`, `qml/NameLink` | Done | "Go to album" and "Go to artist" in the song menu and in the overflow sheet. |
| Links on names (artist, album) | `qml/NameLink`, `qml/NameLine` | Done | `onGoToArtist` in track rows. |
| Song details (tags, file, bit rate) | `Core::song_details` | Done | `CoreHandle.song_details` and `SongDetailsDialog` from the song menu and the overflow sheet. |
| Share a song or an album (link) | not on the desktop | N/A | Navidrome shares are not used by the desktop either. No work is planned. |
| Pin for offline (song, album, playlist) | `qml/OfflineMenuItem`, `Command::Pin`, `Unpin` | Done | The song menu, the overflow sheet of the player, and the toggle of an album and of a playlist (offline O5). |

## 7. Playlists

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Show a playlist and play it | `qml/PlaylistsPage`, `qml/PlaylistList` | Done | `ui/detail/PlaylistDetailScreen.kt`. |
| Create a playlist (with songs) | `qml/NewPlaylistDialog`, `Command::PlaylistCreate` | Done | `playlist_create`: the picker (with songs) and the button "New playlist" of the Playlists list (empty). New playlists are private. The user makes one public in the playlist menu. |
| Add songs to a playlist | `qml/AddToPlaylistMenu`, `Command::PlaylistAddSongs` | Done | `playlist_add_songs` and `song_ids` from the song menu, the player sheet, the album menu, and the playlist menu. |
| Rename a playlist | `Command::PlaylistRename` | Done | Playlist menu, `playlist_rename`. |
| Delete a playlist | `Command::PlaylistDelete` | Done | Playlist menu with a confirmation dialog, `playlist_delete`. |
| Remove a song from a playlist | `Command::PlaylistRemoveAt` | Done | "Remove from playlist" in the song menu, `playlist_remove_at`. |
| Reorder songs of a playlist | `Command::PlaylistMove` | Done | Drag handle, and "Move up" and "Move down" for screen readers, `playlist_move`. |
| Make a playlist public or private | `Command::PlaylistSetPublic` | Done | Playlist menu, `playlist_set_public`. The detail screen shows "Public". |
| Playlists of other users (shared playlists) | `qml/PlaylistsPage` ("Shared playlists"), `LibraryQuery.playlist_owner`, `shared_playlists_only` | Done | `PlaylistRow.owned` makes a shared playlist read only. `ListFilter.own_playlists_only` and `shared_playlists_only` filter the tabs in `PlaylistsScreen`. |
| Export a playlist (file) and copy a playlist code | `Command::PlaylistExport`, `qml/PlaylistsPage` | Missing | In the core. Not in UniFFI. |
| Load a playlist code or file | `qml/PlaylistsPage` ("Load code or file...") | Missing | In the core. Not in UniFFI. |
| Save the queue as a playlist | `qml/QueueModule` | Done | See the queue section. |

## 8. Lyrics and media extras

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Lyrics (synced, word-level, unsynced) | `qml/LyricsModule`, `core/lyrics.rs`, `flutterplay-lyrics`, `flutterplay-lrc` | Done | Synced, word-level, and plain lyrics show in the player (`ui/player/LyricsPanel.kt`, `rust/crates/flutterplay-android/src/lyrics.rs`). The active line highlights each word progressively when word cues exist. A tap on a line seeks, and a scroll by hand stops the follow until the user taps "Follow". |
| Lyrics of pinned songs on the device | `core/lyrics.rs` (local source), `flutterplay-offline` | Done | The downloader stores the lyrics with each pinned song. The core reads them first, also in offline mode (`audio_tests.rs`). |
| Lookup of lyrics on lrclib.net | `Command::SetLookupOnLrclib`, `core/lrclib.rs` | Done | Settings, Playback, "Look up on lrclib.net" (off by default). `CoreHandle.set_lookup_on_lrclib`. |
| Cover art | `qml/CoverArt`, `core::Core::cover_art` | Done | `CoreHandle.cover_url`, `ui/common/CoverLoader.kt`. |
| Cover cache with a size limit and "Clear cache" | `core::Core::cover_art`, cover cache in `AppPaths.cache_dir` | Done | Settings, Data and storage (`SettingsModel.clearCache`). The limit and the button cover the cover disk cache (`coverCache`) only. A new limit applies immediately. |
| Colours from the cover art | `qml/Main`, `desktop/dynamic_theme.rs`, `flutterplay-theme` | Done | Colour source "Album art" (`ui/theme/`, `material_palette_from_image`). |

## 9. Scrobbling and history

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Scrobble plays to the server | `qml/PlaybackSettingsPage`, `core/scrobble.rs`, `Command::SetScrobbleEnabled` | Partial | The core scrobbles with its default (on). No setting to turn it off (excluded from version 1 as a UI). |
| Private mode | `Command::SetPrivateMode`, `qml/PlaybackModeButton` | Missing (excluded from version 1) | In the core. Not in UniFFI. |
| Queue of scrobbles while offline | `core/scrobble.rs`, `flutterplay-store/scrobble_store.rs` | Done | In the core. The queue works without a UI. |
| Local play history | `qml/HistoryPage`, `flutterplay-store/play_history_store.rs` | Missing | The core records plays. No UniFFI call reads them. |
| Listening statistics | `qml/StatsPage`, `listening_stats_store.rs` | Missing | The core computes them. Not in UniFFI. |
| Discord Rich Presence | `qml/DiscordSettingsPage`, `flutterplay-discord` | N/A | Desktop only. |

## 10. Offline mode and downloads

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Pin songs, albums, playlists for offline play | `qml/OfflineMenuItem`, `qml/OfflineAction`, `Command::Pin`, `Unpin`, `flutterplay-offline` | Done | The core makes its own downloader (test O0). UniFFI: `pin`, `unpin`, `pins`, `song_states` (offline O3). The toggle in the album and playlist screens works (O4). The song menu, the player sheet, and the state icons work (O5). The screen "Downloads" lists the pins and removes them (O6). |
| Downloads popup, progress, retry, pause | `qml/OfflinePopup`, `Command::PauseDownloads`, `ResumeDownloads`, `RetryFailedDownloads` | Done | UniFFI: `pause_downloads`, `resume_downloads`, `retry_failed_downloads`, and the `Downloads` update (offline O3). The notification of the job has the progress, "Pause", and "Resume" (O4). The screen "Downloads" has the status rows, the pause button, "Try again", and "Download now" (O6). |
| Offline mode (manual and automatic) | `qml/OfflineBar`, `Command::SetOfflineMode`, `SetOfflineProbeInterval` | Done | UniFFI: `set_offline_mode`, `set_offline_probe_interval`, `report_network_lost`, and the `Offline` update. The switch "Work offline" saves the choice in DataStore and the app sends it at each start. The reconnect check interval is in Settings, Downloads. Network loss switches to automatic offline mode immediately. A network that returns ends automatic offline mode only. |
| Queue of writes while offline (stars, ratings, playlists) | `flutterplay-offline/write_queue.rs` | Done | In the core. The count of waiting writes is `SessionView.pending_writes` (offline O3). The offline bar shows it (O6). |
| Storage folder and move | `qml/OfflineSettingsPage`, `Command::ChangeStorageDirectory`, `ConfirmFolder` | Done | UniFFI exposes `confirm_folder`, `cancel_folder_choice`, `change_storage_directory`, `cancel_storage_move`, `OfflineSettings`, `FolderRejected`, and `StorageMoveFinished`. Settings, Downloads shows the current folder and lets the user select internal storage, external app storage, or a custom writable folder. A move dialog shows progress and lets the user cancel the move. A sign out deletes the downloaded files of the profile. |
| Download quality, "download all again" | `Command::SetOfflineSettings`, `RedownloadAll` | Done | UniFFI: `set_offline_settings` and `redownload_all` (offline O3). The page "Downloads" of Settings has the format, the bit rate, and the dialog (O6). |
| Offline state icons and badges | `qml/OfflineStateIcon`, `qml/OfflineBadge` | Done | Offline O5. |
| Play a downloaded file (path from the core) | `flutterplay-core/stream_urls.rs` (`local_file`), `playback/ExoAudioPlayer.kt` | Done | No UI. Tested with generated files (offline O2). A file exists after a pin (UniFFI calls of O3, screens of O4 and O5). |
| Redirect rule of downloads (http origins that the user confirmed) | `flutterplay-api/reqwest_transport.rs` (`redirect_policy`), `flutterplay-offline/reqwest_downloader.rs` | Done | The downloads and the API share one rule (offline O1). No UI. |
| Download only on Wi-Fi | not on the desktop | Done | Core gate `SetDownloadNetworkAllowed` and `StopReason::Metered`, the setting `downloadWifiOnly` (default on), and the job constraint work (offline O4). The page "Downloads" of Settings has the switch, and the status row has "Download now" (O6). |
| Cache for streamed audio (not a pin) | not on the desktop | Done | `AudioCache` (Media3 `SimpleCache`) in `filesDir/audio-cache`, key `profile/song/limit-format` from the core (`LoadRequest.cache_key`), limit Off to 5 GiB (default 512 MiB), rows on the page "Data and storage", cleared at the sign out (offline O8). Size limit changes apply immediately (`AudioCache.updateLimit`). |

Offline downloads are complete (offline O9). Still missing or not tested in this area:

- A pin for an artist or a genre (the core has no such pin).
- Not tested: the button "Stop" of the Task Manager, a kill by low memory other than SIGKILL, a transcoded stream (no length) in the audio cache against a real Navidrome, and the look of the 512 px cover scaled up in the player while offline.
- Not tested on a phone: everything above ran on the emulator with the fake server. The real server, TalkBack on the new screens, and the pixel check of the colour pairs on the Pixel are for the user.
- A job for the writes that wait when the process is dead (decision D7: none; the writes go out at the next start).


## 11. Settings

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Theme: light, dark, system | `qml/GeneralSettingsPage`, KDE colour scheme | Done | `ui/settings/AppearancePage.kt`. |
| Pure black background | not on the desktop | Done | |
| Colour source: wallpaper, seed colour, album art | `Colours from cover art` (desktop: on or off) | Done | `AppSettings.colorSource`. |
| Choice of the bottom bar tabs | not on the desktop | Done | Settings, Bottom bar. |
| Home grid (columns, tiles, sections) | not on the desktop | Done | Settings, Home grid. |
| Chips in the player (format, output, speed, sleep) | not on the desktop | Done | Settings, Now playing. |
| Progress fill in the mini player | not on the desktop | Done | |
| Streaming quality per network | `qml/AudioSettingsPage` (one value) | Done | Wi-Fi and mobile data. |
| Close to tray, tray icon | `qml/GeneralSettingsPage`, `desktop/tray.rs` | N/A | Desktop only. |
| Notify on song change | `qml/PlaybackSettingsPage`, `desktop/notifier.rs` | N/A | The media notification shows the song. |
| Notify about group events | `qml/PlaybackSettingsPage` | Missing (excluded from version 1) | Group playing is excluded. |
| Keyboard shortcuts, global shortcuts | `qml/ShortcutsSettingsPage`, `logic/app_shortcuts.rs`, `global_shortcuts.rs` | N/A | A phone has no keyboard shortcuts. Headset keys work through the media session. |
| Reset settings per page | `reset_general`, `reset_playback`, `reset_audio` | Done | Per-page reset functions on `AppSettings` and a Reset button with a confirmation dialog on Appearance, Bottom bar, Home grid, Now playing, Playback, Downloads, and Data and storage. |
| Language | desktop English only | N/A | English only on both. |
| About: version and licences | `qml/` (about dialog, KAboutData) | Done | Settings, About. |
| Setting for the core logs or a bug report | `flutterplay-playback/log_redaction.rs` | Missing | The core redacts logs. No UI to share them. |

## 12. System integration

| Feature | Desktop (where in code) | Android status | Notes |
|---|---|---|---|
| Media controls and metadata | MPRIS: `platform-linux/mpris.rs`, `desktop/mpris_link.rs` | Done | `MediaSession` in `playback/PlaybackService.kt` (notification, lock screen, Bluetooth, headset keys). |
| Cover in the media notification | MPRIS `mpris:artUrl` | Done | `playback/CoverBitmapLoader.kt`. |
| Foreground service and playback in the background | not needed | Done | `PlaybackService`. |
| Notification permission | not needed | Done | `ui/player/NotificationPermission.kt`. |
| Media keys | `integration/actionids.cpp`, KGlobalAccel | Done | Through the media session. |
| Android Auto and media browse tree | not on the desktop | Missing | `PlaybackService` serves the session only. A browse tree (library root) is not built. |
| Home screen widget | not on the desktop | Done | `widget/PlaybackWidgetProvider.kt`. Shows cover art, title, artist, and playback buttons. |
| Quick settings tile, lock screen controls | not on the desktop | Partial | The lock screen shows the media notification. No tile. |
| Share target (open a link or a queue code) | not on the desktop | Missing | See "Share the queue". |
| Mobile data and Wi-Fi quality switch | not on the desktop | Done | |
| Backup and restore of settings | not on the desktop | Done | `SettingsBackup` exports and imports `AppSettings` as JSON via Storage Access Framework in Data and storage settings. |
| Wireless debug and test tools | not applicable | N/A | See `WIRELESS_ADB_SETUP.md`. |

## 13. Biggest gaps for a phone player

The order is by value for a phone player. Items that version 1 excludes are marked with an asterisk.

1. (Done) Playlist management on the detail screen: rename, delete, remove a song, reorder, public switch.
2. (Done) Offline downloads and offline mode (offline O0 to O9). Pins, the screen "Downloads", the settings, the job and its notification, the offline bar, offline lists and covers, the audio cache, and the automatic switch on a returned network are built and tested. What is still missing is in section 10.
3. (Done) Lyrics. UniFFI call, the lyrics view in the player, the lrclib switch, and word-level highlighting.
4. (Done) ReplayGain. UniFFI call, the settings, and a gain processor in the audio sink of Media3.
5. Artist page: image, biography, similar artists. The core has `artist_info`. It needs UniFFI calls and a header.
6. (Done) Shuffle options and play modes: shuffle style, repeat count, stop after current song, auto-continue with similar songs, play similar, and pitch correction. The sleep timer menu has "End of album".
7. Play history and statistics. The core stores the data. It needs two UniFFI calls and two screens.
8. Bookmarks* (resume of long tracks and podcasts-like files). The core has the commands.
9. (Done) Android Auto and a media browse tree. A car is a common use of a phone player. It uses a `MediaLibraryService` on top of the library calls.
10. Queue share as a code or as a file, and load of a code. A share sheet is a good fit.
11. Crossfade* and equalizer*. Both need an Android audio path (Media3 effects). The core settings exist.
12. Setting to turn scrobbling and private mode on and off*. The core scrobbles now with no choice for the user.
13. Sort of the search results, "Sync now" for the whole library, and a sign-in again action.

## 14. Core features that exist and UniFFI does not expose

These items are in `flutterplay-core` (a `Command`, an `Update`, or a `Core` method). `CoreHandle` has no call for them.

Commands (`types.rs` `Command`):

- Session: `Refresh`, `NotifyLibraryChanged`, `ClearPlays`.
- Play: `PlaySongs` (with song records), `Stop`, `SetVolume`, `DismissPlayerError`.
- Queue: `QueueAppendSongs`, `QueuePlayNextSongs` (songs that are not in the cache).
- Analysis: `SetAnalysisEnabled`, `RequestAnalysis` (visualiser).
- Settings: `SetScrobbleEnabled`, `SetPrivateMode`, `SetRestoreQueue`, `SetQueueWriteInterval`, `SetCrossfadeSeconds`, `SetEqualizer*`, `ApplyEqualizerPreset`, `SetEqualizerUserPresets`.
- Sleep timer: `ToggleSleepTimer`.
- Bookmarks: `CreateBookmark`, `BookmarkCurrent`, `DeleteBookmark`, `PlayBookmark`.
- Playlists: `PlaylistExport`. (The other playlist commands have a UniFFI call. `PlaylistCreate` always sends `public` false.)
- Group: all `Group*` commands.

Queries (`Core` methods in `queries.rs`):

- `play_history`, `listening_stats`, `artist_info`, `refresh_artist_info`, `song_details`, `share_lookup`, `bookmarks`.
- `cover_art_file`, `cover_cache_path` (Android uses `cover_url` and its own image loader).

Updates (`Update` in `types.rs`) that `CoreHandle.start` drops (the `_` arm of `notice_of_update`): `Levels`, `Scrobble`, `ReplayGain` (the update that confirms the options; the app sets them itself), `Equalizer`,
`SleepTimerFinished`, `BookmarksChanged`, `BookmarkFailed`, `PlaylistExport`, `GoOnlineFailed`,
`PlayOrder`, `Group`, `GroupEvent`, `GroupsFound`, and the other `PlaylistDone` events.
`PlaylistFailed`, `MarkFailed`, `SimilarSongsFailed`, and `Notice` reach the UI as `CoreUpdate::Notice` and show as a message (`notices.rs`). `PlaylistDone(SongsAdded)` shows "Added ...". The `Notice` codes of missing features give no message.

Platform hooks that Android leaves empty in `Platform` (`CoreHandle.start`): `secondary_player` (crossfade), `group`, `transport`.

Other facts for later work:

- `ListFilter` does not carry `playlist_owner` or `shared_playlists_only`, but `LibraryQuery` has them. `playable_only` is in `ListFilter` since offline O3.
- `CoreConfig::default()` is the only configuration. `CoreConfig.lrclib_address` is `None`.
- `CoreHandle.search` has no sort argument. `Core::search` takes one.

## 15. Planned order after milestone 9

The user set this order for the work after milestone 9:

1. (Done) Home screen widget.
2. (Done) Playlists and lists work (add whole album or playlist, shared playlists tab, song details, ratings and play counts on rows, saved sort order, fast scroller on remaining lists).
3. (Done) Queue work ("Playing from" source line, clock start times toggle, custom sleep timer dialog, "Play similar" for albums, queue restore and write interval settings, skip notices, gapless ReplayGain sync).
4. (Done) Group listening ("Listen together").
5. (Done) Word-level lyrics.
6. (Done) Visualiser.
7. (Done) Offline and settings work (selectable storage folder, immediate offline switch on network loss, probe interval setting, per-page reset, immediate cache size limit).
8. (Done) Internet radio. `CoreHandle` exposes `radio_stations`, `play_radio`, `create_radio_station`, `update_radio_station`, and `delete_radio_station`, with `RadioStationView`, `CoreUpdate.RadioStationsChanged`, and `NoticeView` radio notices. `ui/radio/RadioScreen.kt` lists, plays, creates, edits, and deletes stations, opens station homepages, and respects offline mode.
9. (Partial) Android-specific work. Quick Settings tile (`PlaybackTileService`), settings backup and restore (`SettingsBackup`), core log export (`LogExporter` and `LogRedactor`), scroll position save and restore across process death, and `PagedList` page eviction are Done. Real-device and real-server checks remain pending hardware and server verification.
