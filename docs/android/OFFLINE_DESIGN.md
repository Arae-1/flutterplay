<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay for Android: offline listening, design and technical plan

This document defines the offline feature of the Android app. It has two parts.
Part A is the product and UX design. Part B is the technical plan, with milestones and tests.
The first version of the app excludes this feature ([ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 1).
This document replaces that exclusion for the items in section 1 of this document.
The desktop design is in [../../OFFLINE_UI.md](../../OFFLINE_UI.md). The architecture is in [ANDROID_ARCHITECTURE.md](ANDROID_ARCHITECTURE.md).

Marks in this document:

- **Verified (code)**: the author read the code in this repository.
- **Verified (docs)**: the author read the official Android page on 2026-11-26.
- **Guess**: the author did not verify it. A milestone test shall check it.

All texts, names, and sizes in the examples are invented.

## 1. Scope

In scope:

- Pin an album, a playlist, or a song. The app downloads the files and plays them without a network.
- A screen "Downloads" with the pins, the progress, and the problems.
- Download rules: Wi-Fi only, quality, a size limit, pause and resume.
- Offline mode, manual and automatic, with an offline bar.
- A cache for streamed audio (not a pin).
- Offline covers. Offline library lists.

Not in scope:

- A pin for an artist or a genre. The core has no such pin (**verified (code)**, `PinKind` has song, album, and playlist).
- A choice of the storage folder. See section 9.1.
- A screen for scrobbles. The core queues scrobbles by itself (section 15).
- Lyrics. Group playing. Both stay excluded.
- Tablet layouts.

## 2. Entry points

| Entry | Where | What it does |
|---|---|---|
| Menu item "Available offline" | Song menu, album cover menu, playlist menu | Pin or unpin the item |
| Toggle button | Action row of album and playlist detail | Pin or unpin the item |
| Row "Available offline" | Overflow sheet of the player | Pin or unpin the song that plays |
| State icon | Song rows, album tiles, playlist rows | Shows the state. Not a control |
| Screen "Downloads" | More menu of the bottom bar, Settings card "Downloads", the offline bar, the download notification | The list of pins |
| Card "Downloads" | Settings | The download settings (section 4.4) |
| Offline bar | Top of every main screen, in offline mode | Shows the mode. Action "Go online" |
| Notification "Downloads" | Status bar | Progress. Action "Pause" or "Resume" |

The tab "Downloads" is the eighth tab of the bottom bar editor ([ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 7.11).
It is off by default. The More menu then shows: Playlists, Favourites, Downloads, Settings.

## 3. Labels

Use the same word for the same thing in all screens. The words are:

| Word | Meaning |
|---|---|
| Available offline | The pin of an item. The check mark of a menu item and of the toggle button |
| Downloads | The screen, the notification, and the settings card |
| Offline | The mode of the app without the server |

Rules from [ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 3 apply. There is no permanent text that explains an element.
Exceptions: "Used for new downloads." (section 4.4) is needed because the user otherwise expects that old files change.
All texts are in `strings.xml`. The core sends codes, not texts.

## 4. Screens

### 4.1 Pin controls

**Menu item.** A checkable menu item (`SelectableDropdownMenuItem`, with a check mark) with the text "Available offline". It is the last item of the song menu,
after "Go to artist". The playlist detail and the album detail have the toggle button instead (see below).

- Checked: the pin of this item exists (also while the pin is not stored yet: the check mark follows the tap at once).
- Dimmed in offline mode when it is not checked, because the pin needs the server (**verified (code)**, `Command::Pin` comment: "This is not possible in offline mode").
  **Plan correction (O5):** a disabled Compose menu item takes no tap, so it cannot show a message. The item looks disabled (opacity 0.38, the Material rule) and stays active. The tap sends the pin, and the core answers with the notice `OfflineNotPossible`, which shows the message "Not available in offline mode". The toggle button and the row of the overflow sheet follow the same rule (`pinDimmed`, JVM test; `PinUiTest.aNewPinInOfflineModeShowsTheMessageAndAPinStaysRemovable`).
- A checked item stays enabled in offline mode. A tap removes the pin. A remove needs no server.
- A song that is ready only because its album is pinned shows the item as not checked. The check mark means "pinned", not "ready".
  This matches the desktop rule (OFFLINE_UI.md assumption A4).

**Toggle button** (album detail and playlist detail). A 48 dp icon toggle button in the action row, between the favourite toggle and the more button.
Icon: download arrow when off, a check inside a circle when on. It uses the expressive toggle shapes of the other icon buttons.
The row has a width of 364 dp at a phone of 412 dp. Content: split button about 132 dp, four icon buttons of 48 dp, four gaps of 8 dp = 356 dp.
**Verified (test, O5)**: the app has no more button in the action row, so the row has the split button and three toggle buttons of 56 dp. `PinUiTest.theActionRowOfTheAlbumHoldsAllButtonsInOneLine` checks on a screen of 412 dp that the buttons share one line, do not overlap, and stay inside the margin of 24 dp.
The more menu has no second entry for the same action. **Plan correction (O5):** section 2 also names the album cover menu and the playlist menu for the item "Available offline". This contradicts the rule above. The toggle button is the control of an album and of a playlist, so these two menus get no item. The album tile has no menu. Only the song menu and the overflow sheet get the control.

**Player overflow sheet.** A new row "Available offline" with a switch, after "Add to playlist". It acts on the song that plays.

**Remove with a dialog.** The remove of an album pin or a playlist pin from the screen "Downloads" asks first (`ConfirmDialog`, 28 dp corners):

- Title: "Remove from offline".
- Text: "Remove “%1” from offline? The downloaded files are deleted."
- Buttons: "Cancel", "Remove".

A song pin and a menu toggle remove at once. The user already made two steps (menu, then item).
This is the rule of the desktop app (OFFLINE_UI.md question Q1).

### 4.2 State icons

States of an item (the same names as the desktop app, OFFLINE_UI.md section 6.1):

| State | Meaning | Icon | Colour role | Description for a screen reader |
|---|---|---|---|---|
| Not pinned | No pin | none | none | none |
| Waiting | Pinned. The download did not start | outline download arrow | `on-surface-variant` | "Waits for the download" |
| Downloading | A file is in transfer | circular progress, determinate when the size is known | `primary` | "Downloading" |
| Ready | All files are on the device | filled check circle | `primary` | "Available offline" |
| Failed | A file failed after the last try | error circle | `error` | "The download failed" |
| Waiting for Wi-Fi | The Wi-Fi only rule holds the download | outline download arrow with a small Wi-Fi mark | `on-surface-variant` | "Waits for Wi-Fi" |

Placement:

- **Song row**: a 16 dp icon, 8 dp before the duration. The icon shows only when the state is not "Not pinned".
  There is no reserved column. The title block gets 24 dp narrower in a row with an icon.
- **Album tile** (cover about 164 dp): a badge of 24 dp in the bottom right corner of the cover, 8 dp from the edges.
  The badge is a circle of colour `surface-container-highest` at 90 percent. It holds a 16 dp icon.
  The badge shows only for the pin of the album itself. An album that has ready songs only through a playlist pin has no badge.
- **Playlist row**: a 16 dp icon at the end of the row. **Plan correction (O5):** `ListRow` has one text for each line and no slot inside the second line, so the icon sits in the end slot of the row.
- **Queue row**: no icon. In offline mode a row that cannot play has the opacity 0.38 (the Material rule for disabled content).
- Not shown: artist rows, genre rows, the mini player pill, the full-screen player.

Each icon has a minimum contrast of 3:1 against its background (WCAG, shapes). Test every colour scheme as in [ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 6.

Motion: a change of state cross-fades the icon with `fastEffectsSpec` of the motion scheme. The progress ring uses no extra animation
except the update of its value. With "remove animations" on, the icon changes at once.

### 4.3 Screen "Downloads"

A destination above a tab (like Albums). It shows the bottom bar and the pill. Layout from top to bottom:

1. Top row (48 dp): back arrow, the title "Downloads", a pause or resume icon button, and a more button.
   - Pause button: visible while files wait. Icon "pause" when running. Icon "play" when paused. Tooltip "Pause the downloads" or "Resume the downloads".
   - More menu: "Try again" (only with failed files), "Download all again…", "Settings".
2. Status block (only the parts that apply, one under the other, each a 56 dp row with 24 dp side margin, radius 20 dp, colour `surface-container`):
   - Problem (colour `error-container`, text `on-error-container`): "The disk is full." with the action "Try again".
     Other texts: "The offline folder is not available." and "The files cannot be written to the offline folder."
   - Run: "Downloading 3 of 12" with a determinate linear progress bar (4 dp high) under the text.
   - Held by the network rule: "Waits for Wi-Fi". Action "Download now" (section 9.3).
   - Held by offline mode: "Downloads wait until the app is online".
   - Paused: "Paused: 3 songs wait".
   - Failures: "2 downloads failed" with the action "Try again".
3. The list of pins. A row is 72 dp high: cover 48 dp (radius 12 dp), the name (`bodyLarge`), a second line (`bodyMedium`, `on-surface-variant`),
   a state icon (16 dp), and a remove button (48 dp, icon "remove"). A pin with files that wait shows a 4 dp linear progress bar (`playableCount` of `songCount`).
   The second line is: kind, then "12 songs", then the size, joined with " · ".
   Examples: "Album · 12 songs · 96.4 MiB", "Playlist · 14 of 40 songs", "Song · 8.1 MiB".
   Parts that apply are added: "2 failed", "1 not on the server any more".
   A tap on an album row or a playlist row opens its detail screen. A tap on a song row does nothing.
   The order is by name without regard to case, then by kind. The order never depends on the state, so a row does not move while the user aims at it.
4. Footer line (colour `on-surface-variant`): "3.4 GiB used · 212 GiB free", or "3.4 GiB used" when the free space is not known.
5. Empty list: a placeholder with the text "Nothing is available offline".

Side margins are 24 dp. The list has a bottom padding of 66 dp (pill rule). Pull down does nothing: the list is local.
A screen reader gets the actions "Remove from offline" on each row.

### 4.4 Settings card "Downloads"

New card in the Settings root, after "Playback". Round icon, title "Downloads", one line of text with the used space ("3.4 GiB").
The sub-screen has these groups, in this order. Rows follow the style of the screen "Playback" (value at the end of the row, a menu on tap):

| Group | Row | Values | Default |
|---|---|---|---|
| Mode | Work offline | switch | off |
| Network | Download only on Wi-Fi | switch | on |
| Quality | Format | Original file, MP3, Opus, AAC | Original file |
| Quality | Bit rate (only when the format is not Original) | 64, 96, 128, 192, 256, 320 kbit/s | 192 kbit/s |
| Quality | (button) Download all again… | dialog | none |
| Storage | Download limit | No limit, 2, 5, 10, 20, 50 GiB | No limit |
| Storage | Used space | text: "3.4 GiB (412 songs)" | none |
| Storage | Free space | text | none |

- The values of format and bit rate are the values of the core (**verified (code)**, `OfflineQuality`: formats `mp3`, `opus`, `aac`; rates 64, 96, 128, 192, 256, 320).
- The first choice of a format uses 192 kbit/s (the same rule as the desktop app, OFFLINE_UI.md assumption A6).
- Under the Format and Bit rate rows: "Used for new downloads." (`bodyMedium`, `on-surface-variant`).
- "Download all again…" opens a dialog. Title: "Download all again". Text: "Download all songs again that have another quality? The files stay available until the new files are ready."
  Buttons "Cancel", "Download". The button is disabled in offline mode and without pins.
  Result as a message: "%1 songs are queued for a new download." or "All songs have this quality already." (**verified (code)**, `NoticeCode::RedownloadQueued` and `RedownloadNothingToDo` exist).
- "Work offline" is the manual offline mode. A tap on the switch sends the choice at once. See section 11.
- The row "Download limit" is new in the Android app (the desktop app has no limit; OFFLINE_UI.md section 13). See section 9.5.

The card "Data and storage" gets two more rows ([ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 7.11):

| Row | Values | Default |
|---|---|---|
| Audio cache limit | Off, 256 MiB, 512 MiB, 1 GiB, 2 GiB, 5 GiB | 512 MiB |
| Audio cache (button) | Shows the used size. A tap clears it ("Clear audio cache") | none |

The existing rows (cover cache size and limit, "Clear cache") stay.
**As built (O8):** the page "Data and storage" has two groups, one for each cache. Each group has the size limit (radio choices), the size in use, and a button. The labels of the old group now say "Cover": "Cover cache size limit", "Cover cache in use", "Clear cover cache"; the new group says "Audio cache size limit" (choices "Off", 256 MiB, 512 MiB, 1 GiB, 2 GiB, 5 GiB), "Audio cache in use", and "Clear audio cache". The card shows "Covers, audio". A new limit applies at the next start (section 13.2).

### 4.5 Offline bar

A bar at the top of the content area of the main screens, under the status bar. It shows in offline mode only. Online it takes no space.

- Height 40 dp, side margin 8 dp, radius 20 dp, colour `tertiary-container` (manual) or `error-container` (automatic), text `on-*-container`, `labelLarge`.
- Text, first sentence by state: "Offline mode is on." (manual) or "The server cannot be reached." (automatic).
- A second sentence when writes wait: "%1 change waits for the server." or "%1 changes wait for the server." (favourites, ratings, playlist edits, and scrobbles).
- An action button "Go online" (a text button, 48 dp high). While the probe runs, the text is "Connecting…" and the button is disabled.
- A tap on the text opens the screen "Downloads".
- Not in the full-screen player and in the sign-in screen. The player shows no bar.
- The bar has no close button. It is a state, not a message.
- A failed "Go online" shows the message "The server cannot be reached." (snackbar).

Motion: the bar slides in and out with `defaultSpatialSpec`. With "remove animations" on, it appears at once.
Accessibility: the bar is a live region (polite). The action has the description "Go online".

### 4.6 Library lists in offline mode

- Each list reads with the filter `playable_only` (section 12). The counts and durations are those of the ready songs.
- Empty-list texts in offline mode: "No albums are available offline", "No artists are available offline", "No songs are available offline", "No genres are available offline", "No playlists are available offline".
- "Play", "Shuffle", "Play next", and "Add to queue" use the ready songs only.
- Search reads the library cache, so it works. The results show only items with ready songs (**verified (code, test, O6)**: `Core::search` reads the library with `playable_only` in offline mode, and `OfflineScreensTest.theListsShowTheReadySongsOnlyAndPlayQueuesOnlyThose` checks that a search for "Album 0000" shows the pinned album and no other).

### 4.7 Controls that are not available in offline mode

A control that cannot work is disabled, not hidden. A tap on it shows the message "Not available in offline mode".
The list is the same as the desktop list (OFFLINE_UI.md section 8):

- "Available offline" (to add a pin), "Download all again…", "Try again" of the failures.
- "Refresh" of the library and the pull-to-refresh of Home. A pull shows the message and does not start a refresh.
- "Add to playlist", "New playlist", "Rename", "Delete", "Make public", "Remove from playlist", and the drag of rows in a playlist.
- "Save" of the queue as a playlist.

Controls that stay enabled: favourite hearts and ratings (the core queues the write), pause and resume of downloads, the remove of a pin.

### 4.8 Notification of downloads

- Channel "Downloads", importance low (no sound, no pop-up).
- While a job runs: title "Downloading 3 of 12", a determinate progress bar, small icon of the app, an ongoing notification.
  Actions: "Pause" (or "Resume" while paused). A tap on the notification opens the screen "Downloads".
- A problem changes the title to the text of the problem ("The disk is full.") and ends the job (section 9.2).
- No notification at the end and no notification for a failure. The screen "Downloads" shows them.
- The notification of playback is separate and does not change.
- Permission: `POST_NOTIFICATIONS` is asked once before the first playback (**verified (docs, code)**, ANDROID_ARCHITECTURE.md section 6.2).
  The user-initiated job does **not** need the permission to run (**verified (test O7, emulator, API 37)**, `OfflineJobTest.theJobRunsWithTheNotificationPermissionDenied`):
  with `POST_NOTIFICATIONS` denied, the job starts as a user-initiated job (`dumpsys jobscheduler`: "started as UIJ: true", "Started with foreground flag: true"),
  all files come to the device, and `NotificationManager.areNotificationsEnabled()` is false and no notification shows. The user then has only the Task Manager
  (the system shows the job there) and the screen "Downloads" (pause, resume, problems). The Android page on user-initiated jobs says that `setNotification` makes the user aware in the Task Manager and in the status bar. It does not say what happens with a denied permission. The test is the source for that case.

### 4.9 Messages

All messages use the snackbar of [ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 7.13. The core sends codes. The new message kinds:

| Kind | Text |
|---|---|
| Pin failed, server not reachable | "“%1” cannot be made available offline. The server cannot be reached." |
| Pin failed, not found | "“%1” cannot be made available offline. The server does not have it any more." |
| Pin failed, server error | "“%1” cannot be made available offline. The server refused the request." |
| Pin failed, over the limit | "“%1” cannot be made available offline. The download limit is reached." |
| Pin failed, no space | "“%1” cannot be made available offline. The disk is full." (**O5**: the text was "The app cannot save it." before and now follows this table) |
| Pin in offline mode | "Not available in offline mode" |
| Download again | the two texts of section 4.4 |
| Probe failed | "The server cannot be reached." |
| Songs skipped in offline mode | the existing `SongsSkipped` and `NoSongCanPlay` messages |

A pin with the code `Busy` shows no message (the request is a repeat). The code `OfflineNotPossible` shows "Not available in offline mode" (**O5**: the app showed "This needs the server." before; `strings.xml` now has the text of this section).

## 5. Colour roles and shapes (summary)

| Element | Colour roles | Shape |
|---|---|---|
| State icon, ready or downloading | `primary` on the surface | circle 16 dp |
| State icon, waiting | `on-surface-variant` | circle 16 dp |
| State icon, failed | `error` | circle 16 dp |
| Album badge | `surface-container-highest` at 90 percent, icon `primary` | circle 24 dp |
| Status row, normal | `surface-container`, text `on-surface` | radius 20 dp, height 56 dp |
| Status row, problem | `error-container`, text `on-error-container` | radius 20 dp |
| Offline bar, manual | `tertiary-container`, text `on-tertiary-container` | radius 20 dp, height 40 dp |
| Offline bar, automatic | `error-container`, text `on-error-container` | radius 20 dp, height 40 dp |
| Linear progress | track `surface-container-highest`, fill `primary` | 4 dp high, flat (the wave is only for the full-screen player) |

Every text and icon shall pass the contrast rules of [ANDROID_DESIGN.md](ANDROID_DESIGN.md) sections 6 and 7.12 for all three colour sources, in light, dark, and pure black.
The new pairs to test: `on-tertiary-container` on `tertiary-container`, `on-error-container` on `error-container`, `error` on the surface,
and `primary` on `surface-container-highest`.

## 6. Numbers (dp)

| Item | Value |
|---|---|
| Touch target | 48 dp at least |
| State icon | 16 dp |
| Album badge | 24 dp, 8 dp from the cover edges |
| Pin row | 72 dp high, cover 48 dp, cover radius 12 dp |
| Status row | 56 dp high, radius 20 dp |
| Offline bar | 40 dp high, side margin 8 dp, radius 20 dp |
| Linear progress | 4 dp high |
| Screen side margin | 24 dp |
| List bottom padding | 66 dp |
| Toggle button in the action row | 48 dp |
| Dialog corner radius | 28 dp |

## 7. Accessibility

- Every icon that carries a state has a content description (the column "Description for a screen reader" in section 4.2). The state never depends on the colour alone: the shape of the icon differs.
- Each progress bar has a progress description ("3 of 12"). The value updates at most 4 times each second.
- A change of state of a pin row sends no announcement. A failure and a problem send a polite announcement through the snackbar and the status row.
- The pin rows have the custom actions "Remove from offline" and "Open".
- All controls have a size of 48 dp. The icon of 16 dp is not a control.
- The offline bar is a polite live region.

## 8. Error cases

| Case | Behaviour |
|---|---|
| Pin while offline | Disabled item. Message "Not available in offline mode" |
| Pin: server error | Message of section 4.9. The check mark goes back to off |
| Disk full | The core stops all downloads (`StopReason::DiskFull`). The status row shows the problem. "Try again" resumes |
| Write error | Same, with `WriteError` |
| File missing on the disk | The core finds it at the next play (`report_lost_file`) and the song is queued again (**verified (code)**, `local_file` in `stream_urls.rs`) |
| Song removed from the server | The pin row shows "1 not on the server any more" |
| Failed after 4 tries | The state Failed. "Try again" retries all failed files (**verified (code)**, `MAX_ATTEMPTS = 4`) |
| Wi-Fi only and a metered network | The state "Waiting for Wi-Fi" (section 9.3) |
| The user stops the app in the Task Manager | The process ends, the system does not call `onStopJob` and does not schedule the job again (**verified (docs)**, page "User-initiated data transfer jobs"). The button itself is **not tested** (no adb command presses it). `am force-stop` is not the same: the system starts the process again within 50 ms for the job service (to end the job), and the core resumes the downloads in that process. At a start the core resumes the files with the `.part` file and a range request (**verified (test O7, emulator)** after a SIGKILL and after `am force-stop`: the request has a `Range` header that starts at the saved size of the `.part` file, the fake server answers 206, and the `.part` file goes away) |
| The system kills the process (low memory) | **Verified (test O7)** with a SIGKILL: the system keeps the job and runs it again by itself in less than 45 s. The app starts, the core resumes the `.part` files with a range request, and the downloads end with no visit of the user |
| Offline without a pin | The lists are empty. The placeholders of section 4.6 show |
| Plain HTTP server | The same rules as for streams. A redirect to an unconfirmed http origin stops the download (section 10) |

---

# Part B: technical plan

## 9. Downloads

### 9.1 Findings in the code (all verified (code))

| # | Fact | Source |
|---|---|---|
| F1 | The core makes its own downloader (`ReqwestDownloader`, tokio and reqwest) and an `OfflineManager` when the transport starts. `Platform` has no downloader field. So Android needs no Kotlin transfer engine. | `flutterplay-core/src/core.rs` (near line 320), `handle.rs` |
| F2 | The note "Platform needs a downloader" in FEATURE_PARITY.md section 10 is old. **Closed in O3** (FEATURE_PARITY.md is updated). | `docs/android/FEATURE_PARITY.md` |
| F3 | The default folder of the files is `data_dir/offline`. Android sets `data_dir = filesDir/core`. So the default folder is `filesDir/core/offline`. | `offline_settings.rs`, `FlutterplayApplication.kt` |
| F4 | A pin needs `storage_chosen`. Without it the core sends `FolderChoiceNeeded` and waits for `ConfirmFolder`. | `types.rs` (`Command::Pin`) |
| F5 | The core reads the files with `std::fs` paths. A Storage Access Framework URI cannot work. | `offline_storage.rs` |
| F6 | The core gives the path of a ready file to the player as a bare path, with `local: true`. | `playback_controller.rs` (`stream_start_at`) |
| F7 | `ExoAudioPlayer` built the media source with `OkHttpDataSource.Factory` only. A path could not load. **Closed in O2.** | `ExoAudioPlayer.kt` (`createPlayer`) |
| F8 | In offline mode `stream_url` is empty, and a song plays only when it is in the local file index. The queue skips other songs with `SongsSkipped`. | `stream_urls.rs`, `notices.rs` |
| F9 | The offline mode switches to automatic after 3 failures in a row. A probe runs every 30 seconds with a time-out of 8 seconds. | `offline_mode.rs` |
| F10 | `Command::SetOfflineMode(false)` leaves the manual mode too. The core does not store the manual choice. The UI shall store it and send it at the start. | `types.rs` |
| F11 | The core sets `downloads.set_allowed(!offline)` on each change of the offline state. `StopReason::NotAllowed` means "offline". | `core.rs` (`offline_changed`), `offline_downloader.rs` |
| F12 | The downloader runs 2 files in parallel (maximum 3), keeps 100 MiB of free space (`FREE_SPACE_MARGIN`), and tries a file 4 times. | `offline_downloader.rs` |
| F13 | The downloader loads covers at 512 px and lyrics for the pins. The library cache (SQLite) holds the metadata. | `offline_downloader.rs` (`COVER_SIZE`, `LYRICS_BATCH`) |
| F14 | The redirect rule of the downloader stopped only a redirect from https to http. It did not use `ConfirmedOrigins`. A redirect from one http origin to another unconfirmed http origin went on. **Closed in O1.** | `reqwest_downloader.rs`, `flutterplay-api/src/reqwest_transport.rs` (`redirect_policy`) |
| F15 | The core writes scrobbles and "now playing" to the write queue (a SQLite table) when offline, and sends them later. | `scrobble.rs`, `write_queue.rs` |
| F16 | The UniFFI handle had no offline command, no offline update, and no `playable_only` in `ListFilter`. `notices.rs` returned `None` for `FolderChoiceNeeded` and `Redownload*`. **Closed in O3**, except the two commands of O4. | `handle.rs`, `library.rs`, `notices.rs` |
| F17 | `Song` has the field `size` (bytes). The core can check a limit at the pin. | `flutterplay-types/src/records.rs` |
| F18 | `Core::cover_art_offline_file(cover_art_id)` exists. UniFFI does not export it. | `flutterplay-core/src/queries.rs` |
| F19 | The core has a downloader with the configuration of the Android crate: a pinned album downloads into `data_dir/offline`, and the core gives the path of the file to the player. | **Verified (code, test)**. O0: `offline_tests.rs` in `flutterplay-android` |

### 9.2 Job that keeps the downloads alive

The transfers run in the Rust process. The Android part has one task: keep the process running and show a notification while files download.

**Choice: a user-initiated data transfer job (UIDT) of `JobScheduler`.** Not a foreground service of type `dataSync`, and not WorkManager.

Reasons (**verified (docs)**: developer.android.com `uidt`, `data-transfer-options`, and `long-running` pages):

- The pages describe UIDT jobs for "downloading a file" that the user starts, with a notification, and say they "may be able to run for an extended period of time".
  The `data-transfer-options` page names the case "a media app might let users download albums to play locally".
- UIDT jobs are exempt from the ordinary job quotas. The WorkManager page says that, from Android 16, long-running workers (which use a foreground service) can use up the job quota.
- WorkManager has no API for `setUserInitiated` (the `data-transfer-options` page). A WorkManager worker for more than 10 minutes needs a foreground service.
- The minimum SDK is 36, so UIDT (API 34) needs no fallback.
- The job holds the constraint "unmetered network" for the Wi-Fi rule (`setRequiredNetwork` with `NET_CAPABILITY_NOT_METERED`, the same capability as `NetworkMeter`).
- The system retries the job after a stop that is not caused by low memory. **Plan correction (O4):** the job is not persisted. `setPersisted` needs the permission `RECEIVE_BOOT_COMPLETED`, and a job that starts after a restart of the phone, with no visible app, is not what the user asked for. After a restart the app schedules the job again when the user opens it.
- The `dataSync` limit of hours for apps that target Android 15 or newer: **not verified**. The pages that the author read did not state it. Do not rely on a number.

Facts about stops (**verified (docs)**, `uidt` page):

- A tap on "Stop" in the Task Manager ends the process at once, calls no `onStopJob`, and prevents a new schedule. The notification therefore has the action "Pause".
  The files keep their `.part` state on the disk. The core resumes at the next start.
- The system can stop the job for a constraint, for a long run, for heat, or for low memory. The app must save its state without `onStopJob`. The core already saves the progress every 2 seconds (`PROGRESS_SAVE_MS`, **verified (code)**).
- The app can start a UIDT job only while it is visible, or in the cases of the "background activity start" exemptions. A pin is a user action in a visible app, so this fits.
  The scheduled job runs after the user leaves the app.

Flow:

1. A `DownloadsState` update says that files wait (`overview.queued + overview.downloading > 0`) and the stop reason is `None` or `Metered` (section 9.3).
2. If the activity is STARTED and no job exists, `OfflineJobScheduler` schedules the job: `JobInfo.Builder(JOB_ID, ComponentName(...))`, `setUserInitiated(true)`,
   `setRequiredNetwork(...)` (`INTERNET`, and `NOT_METERED` when "Download only on Wi-Fi" is on), `setEstimatedNetworkBytes(pendingBytes, 0)`.
   `RUN_USER_INITIATED_JOBS` is in the manifest. The service `OfflineJobService` has the permission `BIND_JOB_SERVICE`.
3. `onStartJob` calls `setNotification(params, ID, notification, JOB_END_NOTIFICATION_POLICY_REMOVE)`. **Plan correction (O4):** the policy is `REMOVE`, so the notification goes with the job (section 4.8: no notification at the end). A problem calls `setNotification` once more with the text of the problem and the policy `DETACH`, and then ends the job. It collects the updates of the core and updates the notification at most once each second.
   It returns `true` (work runs on a coroutine).
4. The job calls `jobFinished(params, false)` when no file waits, or when the stop reason is `DiskFull`, `WriteError`, `NoStorage` (with the problem notification), `NotAllowed` (offline), `NoServer`, or `Moving`. **Plan correction (O4):** `UserPaused` does not end the job. The notification then shows "Paused: 3 songs wait" with the action "Resume", so one notification has both actions. The stop reason `Metered` keeps the job too: the constraint of the job holds it. The rules are the pure function `jobStep` (`OfflineRules.kt`, JVM test).
   A user action ("Try again", "Resume", "Go online") that makes files wait again schedules a new job from the visible app.
5. `onStopJob` logs the stop reason and ends the collection. It returns `true` (the system retries) only while files wait and the user did not pause.
   **Plan correction (O7):** the retry of the system does not start. After `cmd jobscheduler timeout` (stop reason 3) the system keeps the job as "ready" (`Num failures: 1`, back-off 30 s, "started as UIJ: false") and never runs it, for more than 3 minutes, also while the app is visible. So `onStopJob` also calls `OfflineJobScheduler.jobStopped()`. When the app is visible, the scheduler schedules a new user-initiated job one second later (the job came again after 1 s in the tests). When the app is not visible, the system retry stays (it did not run in 40 s either), and the next visit of the user changes the inputs of the scheduler, which schedules the job. The core goes on with the transfers while the process lives, so a stop of the job does not interrupt a file: the stop only removes the notification for about one second.
6. A pin that the core makes from a sync at the start of the app also schedules the job (step 1, the activity is STARTED). The scheduling runs on a change of the three values "job wanted", "app visible", and "Wi-Fi only" (`OfflineJobScheduler`). Scheduling again while the job runs would stop it, so the app does not schedule on each count. The app is visible while one activity is started (`ActivityLifecycleCallbacks` in `FlutterplayApplication`).

The media playback service keeps the process alive while music plays. The job and the playback service are independent.

Results of the guesses of O7 (all on the emulator, API 37, `OfflineJobTest`):

- (a) The system retries the job after a constraint stop: **wrong** (see item 5). The stop with the reason 6 (`cmd jobscheduler stop -s 6`, a lost constraint) behaves like the timeout (reason 3). The app schedules the job again.
- (b) `cmd jobscheduler run -f` and `cmd jobscheduler timeout`: **verified**. `run -f` starts the job although the constraint `NOT_METERED` does not hold ("Running job [FORCED]", notification "Downloading 0 of 3", and the core still holds the files with `Metered`). `timeout` calls `onStopJob` with the reason 3, the notification goes away, and the new job brings it back.
- (c) The notification is not needed for the job: **verified** (section 4.8).
- The notification action "Pause" did not work in O4: the `PendingIntent` had an implicit intent (an action and a package), and the receiver has no intent filter. The system delivers no such broadcast. O7 found it with the test and made the intent explicit (`DownloadsNotification`). "Pause" and "Resume" now reach the core (**verified (test)**, the title changes to "Paused: 3 songs wait" and no file ends while paused).
- The job constraint follows the rule: with "Download only on Wi-Fi" on, `dumpsys jobscheduler` shows `NOT_METERED&INTERNET`, and with the rule off, the new job has `INTERNET` only (**verified**).

### 9.3 Rule "Download only on Wi-Fi"

The rule uses the same signal as the playback quality of [ANDROID_DESIGN.md](ANDROID_DESIGN.md) section 7.11: the network is metered when it lacks `NET_CAPABILITY_NOT_METERED`
(`NetworkMeter.metered`, **verified (code)**). So a hotspot that the user marked as metered holds the downloads, and roaming does too.

The existing gate cannot carry this rule. `set_allowed(!offline)` is the offline gate (F11). A second rule on the same flag would overwrite it, and the UI could not tell the two reasons apart.

Change in the core (milestone O4):

- New command `SetDownloadNetworkAllowed(bool)`. The core keeps the value in the downloader.
- New stop reason `StopReason::Metered`. The effective gate is `allowed AND network_allowed`. The order of the reasons in `stop_reason` is: `NoServer`, `NoStorage`, `Moving`, `NotAllowed` (offline), `UserPaused`, `Metered`, then a problem. **Decision (O4):** a pause of the user wins over `Metered`, so a user who paused sees "Paused" and, after "Resume", "Waits for Wi-Fi". The desktop app never sends the command, so its texts have no case for `Metered` (a comment says so).
- `OfflineDownloader::set_network_allowed`, with a test for each of the four combinations.

Change in Android:

- `FlutterplayApplication` sends `SetDownloadNetworkAllowed(!(wifiOnly && metered))` at the start and at each change of `NetworkMeter.metered` or of the setting. The value is `true` while the setting is off.
- The job constraint (section 9.2) matches the same rule, so the system also stops the job on a metered network.
- The status row shows "Waits for Wi-Fi" with the action "Download now". The action sends `SetDownloadNetworkAllowed(true)` for the run, until the network changes (a one-time permission for this metered network). The setting stays on.
  This is the only way to download on mobile data without turning the setting off. The user accepted decision D4. **Verified (test, O6)**: `OfflineScreensTest.theNetworkRuleHoldsTheFilesAndDownloadNowReleasesThem`. **Plan correction (O6):** the job constraint `NOT_METERED` would hold the job while the files load. So `OfflineJobScheduler` gets the value `wifiOnly && !downloadNow`, and the job is scheduled again without the constraint. The release ends when the network changes or the user changes the rule.
- A file that is in transfer when the network becomes metered finishes. The next file waits (**guess**, same as the stream rule: "the song that plays goes on"). **Verified (test, O4): the guess was wrong.** The core stops a file in transfer when the gate closes, as it does for a pause or the offline mode (`abort_all`: the transfer ends, the `.part` file stays, the file is queued again, none fails). The next files wait. The transfer goes on with a range request when the gate opens (`a_file_in_transfer_when_the_network_gate_closes_stops_and_the_next_files_wait`; the range of a `.part` file is tested by `a_part_file_of_a_stop_goes_on_at_the_next_start`). No special case was added.

### 9.4 Storage location

- Default: `filesDir/core/offline` (F3). It is internal, app-specific storage. No permission is needed. Android encrypts it on API 29 and newer. The system removes it when the user uninstalls the app (**verified (docs)**, `app-specific` page).
- The system does not delete files of `filesDir` when the device is low on storage. It may delete files of `cacheDir` (**verified (docs)**). So downloads never use `cacheDir`.
- The backup is off (`allowBackup="false"`, **verified (docs, code)**, ANDROID_ARCHITECTURE.md section 7.3), so the files are not backed up.
- The Android app does not offer a choice of folder in version 1 of this feature. Both target phones have no SD card slot, and the core cannot use SAF URIs (F5).
  The alternative `getExternalFilesDir` is on the same internal flash on these phones (**verified (docs)**: it can be a removable volume on other devices) and gives no gain. See decision D2.
- The app sends `SetOfflineSettings { storage_directory: "", quality_key, storage_chosen: true }` at each start, from DataStore. So `FolderChoiceNeeded` never shows. The notice stays `None` in `notices.rs`, with a test.
- Free space: the core reads it with `statvfs` through `OfflineStorage::free_bytes` (**verified (code)**, unix). **Verified (test)**: `OfflineCoreTest.theFreeSpaceOfTheDiskIsKnown` on the emulator gets a value above 0 from `statvfs` for `filesDir/core/offline`. The app also may read `StorageManager.getAllocatableBytes` (**verified (docs)**) for the settings display. Use one source: the core value.

### 9.5 Storage limit (download limit)

The desktop core has no limit (OFFLINE_UI.md section 13). Android adds one, in the core, because the core knows the sizes.

- New setting in `OfflineSettings`: `limit_bytes` (0 = no limit). New field in `SetOfflineSettings` (a new command variant, `SetDownloadLimit(i64)`, so the stored-settings format of the desktop app does not change).
- Check at the pin: sum of `Song.size` of the new songs that no pin has yet (F17) + `ready_bytes` + `pending_bytes` of the overview. When the sum is above the limit, the pin does not start and the core sends `PinError::OverLimit`.
- An item with transcoding has a smaller real size. The check uses the original size, so it is cautious (**guess**: acceptable; decision D5).
- The limit never deletes files. The user removes pins.
- The check of free space stays: the downloader stops with `DiskFull` when less than 100 MiB remain (F12).

### 9.6 Quality

The quality is the setting of the core (`OfflineQuality`, key `original` or `mp3@192`). It applies to new downloads. "Download all again" requeues files with another quality (**verified (code)**, `redownload_all`).
A file that is ready in the old quality stays playable until the new file is ready (the desktop rule, OFFLINE_UI.md section 6.5).

## 10. Redirect policy shared with `ConfirmedOrigins`

Gap F14. A download URL holds the login token. A redirect from the confirmed http origin to another http origin would send the request, with its token, to an origin that the user did not confirm.

Done in milestone O1 (Rust only):

1. `flutterplay-api` exports the redirect policy: `redirect_policy(Attempt, &ConfirmedOrigins) -> Action` (the body of the old private function, with `MAX_REDIRECTS`).
   `ReqwestTransport` calls it. The rule stays the same: stop at 50 redirects, stop `https` to `http`, stop a change to another http origin that the set does not hold.
2. `ReqwestDownloader::new(handle, confirmed: ConfirmedOrigins)` uses the same function. The copy in `reqwest_downloader.rs` is gone.
3. `Core` gives a clone of `confirmed_origins` to the downloader. The core already keeps the set in step with the open session (`set_profile`, `clear`, **verified (code)**).
4. A blocked redirect of a download makes the transfer fail with the offline code `Network`. The downloader maps every failure of the request to this code (it has no finer codes),
   and the plan keeps that. **Plan correction:** the first plan said that "Try again" would not retry such a file until the set changes.
   That is not so (**verified (code)**): `retry_failed` requeues every failed file and the `retryable` flag of `DownloadOutcome` is not read.
   So a blocked file gets the 4 tries like every network failure, and "Try again" starts it again. It fails again until the set changes. No rule was added. A rule would need a new code
   in `OfflineErrorCode`, and the desktop text list would need a new text.
5. Tests. `flutterplay-offline/tests/redirects.rs` runs the downloader against small http servers: same origin goes on, a confirmed origin goes on, an unconfirmed origin stops
   (and the target gets no request), an address that the user did not confirm does not count, and a chain of more than 50 redirects stops.
   **Plan correction:** the two cases with TLS (https to http stops, http to https goes on) are in `flutterplay-api/tests/redirects.rs`, not in the downloader tests.
   The downloader checks the certificate and the test server has a self-signed one. The two tests use a client with the shared function and `tls_danger_accept_invalid_certs`
   (the method `danger_accept_invalid_certs` is deprecated in reqwest 0.13.5, **verified (code)** in the sources of the crate). The case "https to http stops" had no test before.
6. The Kotlin `PlainHttpInterceptor` (OkHttp) is not involved: the downloader uses reqwest, not OkHttp.

## 11. Offline mode

Manual:

- The switch "Work offline" sends `SetOfflineMode(true)` or `(false)`. The app stores the choice in DataStore (`manual_offline`) and sends it again at each start, because the core does not store it (F10).
- The core refuses the manual mode while the device is in a group. Android has no group feature now, so this does not apply.

Automatic switch:

- The core switches to automatic offline after 3 failures in a row (F9) and probes every 30 s. The app keeps this rule and adds one thing.
- When the system reports a network again (`onAvailable`, or `onCapabilitiesChanged` with a default network after a time with none), the app sends `SetOfflineMode(false)` **only when the state is `Automatic`**.
  The core then probes at once. In `Manual` state the call would end the choice of the user, so the app never sends it then.
- When the system reports no network, the app does not force offline mode. The core finds the loss by its 3 failures. Decision D8 holds.
  **Result (O9):** the core counts only requests that fail to connect (`is_connection_failure`: a network error, not an HTTP status such as 503). Nothing sends a request by itself while the app is idle, so an idle app learns about a loss at the first request that the user or the app makes:
  a screen that loads, a pull to refresh, a favourite, and the write of the play queue (every 15 s while a song plays). With the server gone, three such requests (three forced refreshes of Home in the test) gave the automatic mode at once (0 s). A user who only listens to a streamed song and does nothing else sees it after about 45 s of failed queue writes (3 failures at 15 s, **not measured**).
  If the user finds this slow, a faster switch needs a new core command (for example one probe when the system reports the loss). It is not built.
- Airplane mode: the same rule. The offline bar shows "The server cannot be reached." after the 3 failures. **Verified (test O9, emulator, API 37)**: `cmd connectivity airplane-mode enable` and `disable` (run through `UiAutomation.executeShellCommand`) give `NetworkMeter.returned` after the disable.
  The emulator reaches the fake server by `adb reverse`, which airplane mode does not cut, so the loss of the server in the test comes from the server (control field `unreachableMs`: the server stops to listen for a time and listens again on the same port).
  **Verified (test O9)**: with the server back and the probe timer not due (the first probe at 30 s failed, the next one is at 60 s), the state went from automatic offline to online 3 s after the airplane mode ended, through the call `SetOfflineMode(false)` of the app. A manual offline mode stays through the same change of the network.

State to the UI:

- `Update::Offline(OfflineState { kind, probing })` goes to `CoreSession.offline` (a `StateFlow`). The offline bar and the settings read it.
- The playing song keeps playing when the mode changes. The queue skips songs that cannot play (F8), with the existing message.

The mini player, the player, and the queue show no extra offline state.

## 12. UniFFI surface

All names are for `CoreHandle` in `rust/crates/flutterplay-android/src/handle.rs`. Types are slim records (the style of `library.rs`). The core types are not exported as they are.

Commands (each is a thin call that sends the core command of the same name):

| Method | Core command |
|---|---|
| `pin(kind, item_id)`, `unpin(kind, item_id)` | `Pin`, `Unpin` |
| `set_offline_settings(storage_directory, quality_key, storage_chosen)` | `SetOfflineSettings` |
| `confirm_folder(directory)` | Not exported (**plan correction**, O3). The app sets the folder with `set_offline_settings`, so no screen answers a folder question. A test sends `SetOfflineSettings` before the sign in and checks that a pin works after a sign out and a new sign in |
| `set_offline_mode(manual)` | `SetOfflineMode` |
| `pause_downloads()`, `resume_downloads()`, `retry_failed_downloads()`, `redownload_all()` | `PauseDownloads`, `ResumeDownloads`, `RetryFailedDownloads`, `RedownloadAll` |
| `set_download_network_allowed(allowed)` | `SetDownloadNetworkAllowed` (new, O4) |
| `set_download_limit(bytes)` | `SetDownloadLimit` (new, O4) |

Queries (`suspend fun`):

| Method | Result |
|---|---|
| `pins()` | `Vec<PinRow>`: kind, id, name, cover id, song count, playable count, pending count, failed count, missing count, bytes (from `OfflinePin`, **verified (code)**) |
| `song_states(ids)` | state of each song id that a pin needs (`SongOfflineState`: waiting, downloading, ready, failed), from `Core::offline_snapshot` (**verified (test)**). A song that no pin needs has no row |
| `offline_free_bytes()` | free bytes of the folder, or -1 |
| `cover_offline_file(cover_art_id)` | path of the offline cover, or none (F18) |

Updates (a new `CoreUpdate` case each; they follow the rule "sent only when the value changes"):

| Case | Content |
|---|---|
| `Offline` | kind (online, manual, automatic) and the probe flag |
| `Downloads` | `DownloadsView`: the counts, the bytes, the active files (id, bytes done, bytes total), the stop reason, running, paused, revision |
| `StorageMoveFinished`, `FolderRejected`, `OfflineSettings` | Not exported. The core sends `OfflineSettings` only after `ConfirmFolder` or a move, and the app sends neither (**plan correction**, O3: the update has no use) |

Filter: `ListFilter.playable_only: bool`. The Kotlin lists set it from `CoreSession.offline`. The shuffle, play, and queue calls read it from the same `ListFilter` (**verified (test)** in O3: `list_song_ids`, which `play_list`, `shuffle_list`, and the queue calls use, returns only the songs of the pinned album with `playable_only`).

**Plan correction (O3):** a failed pin has one path only: `NoticeView::PinFailed { kind, id, reason }` (no second `CoreUpdate` case). `PinFailReason` has `Unreachable`, `NotFound`, `ServerRefused`, `Storage`, and `NoServer`; `Busy` gives no notice. The app looks up the name of the item by kind and id (`NoticeHost`).

Notices: `notices.rs` has no `_` arm (**verified (code)**). The arms that return `None` now get a decision:

| Code | Decision |
|---|---|
| `FolderChoiceNeeded` | stays `None`. The app sets the folder at the start. A test checks that it never comes |
| `RedownloadQueued`, `RedownloadNothingToDo`, `RedownloadFailed` | new `NoticeView` cases with the count |
| `OfflineNotPossible` | exists. The text "Not available in offline mode" |
| new `PinError` codes | `NoticeView::PinFailed { kind, name?, reason }` (see below) |

The detail text of an error never goes to the UI (it can hold an address). `PinFailed` carries the code, and the app looks up the name of the item in its own state.

## 13. Android parts

### 13.1 Playback of local files with Media3

The defect F7 is closed in O2 (`ExoAudioPlayer`, `MediaAddress.kt`).

- `DefaultDataSource.Factory(context, OkHttpDataSource.Factory(callFactory()))` replaces the OkHttp factory as the only factory. The OkHttp factory is the `upstream`; O8 wraps it with the cache (section 13.2).
  **Verified (docs)**: the sources of `media3-datasource` 1.11.1 (`DefaultDataSource.open`). The class uses `FileDataSource` when `Util.isLocalFileUri` is true (no scheme, or the scheme `file`), and the base data source (the upstream) for every other scheme that it has no source for, `http` and `https` included.
  The constructor `DefaultDataSource.Factory(Context, DataSource.Factory)` exists (**verified (docs)**, same sources).
- The item for a local file: `MediaItem.Builder().setUri(String)` (**verified (docs)**, `MediaItem` 1.11.1) with a `file` address. `mediaAddress(url)` makes it: a URL that starts with `/` is a path, and `File(path).toURI()` gives the address.
  A bare path would also reach `FileDataSource` (no scheme), but `FileDataSource` itself says that `Uri.parse` on a path with `?` or `#` gives a query or a fragment (its message in 1.11.1), so the app does not give a bare path.
  The load request has no field that tells that the file is local (`LoadSpec` has `token`, `url`, `start_paused`, `start_position_ms`, `replaygain_db`, `next`, and, since O8, `cache_key`; the key is empty for a local file, but a path is still the sign of a local file). The rule "starts with `/`" stays. The core never sends a relative path and no address starts with `/`.
  A JVM test checks the rule (`MediaAddressTest`), and an instrumented test plays a file with a name that holds a space, `#`, `?`, `%`, and a non-ASCII letter.
- Gapless: `LocalPlaybackTest` has the cases local to local, stream to local, and local to stream. ExoPlayer makes an automatic transition to the next item in each case (`MEDIA_ITEM_TRANSITION_REASON_AUTO`) and plays it with no new `load`.
  The test does not measure the gap in the audio. The emulator has no audio output.
- Seek in a local file uses byte seek, with no transcoding offset. The core's `seek_url` is not used for a local file (**verified (code)**, `stream_start_at` returns the file first). `LocalPlaybackTest` seeks inside a file.
- A file that cannot open: ExoPlayer reports `ERROR_CODE_IO_FILE_NOT_FOUND` (the test checks it). **Plan correction:** the first plan said that the queue goes on. It does not (**verified (code)**, `core_tests/player_errors.rs`): an engine error stays on the player
  until the user dismisses it. The core checks the file before it gives the path to the player (`local_file` opens it; a missing file gives `report_lost_file` and the core streams the song or skips it in offline mode),
  so the player gets a missing file only when the file goes in the short time between that check and the load. The test therefore checks that the error reaches the player and that the next `load` plays.

### 13.2 Cache for streamed audio

Purpose: a song that played once plays again with no network use, and a seek does not load the data again. It is not a pin. The user cannot see or choose the files.
Done in milestone O8 (`AudioCache.kt`, `ExoAudioPlayer.kt`). Every Media3 name below was read in the sources of 1.11.1 (`media3-datasource`, `media3-database`, `media3-common`, and `media3-exoplayer`, the `-sources.jar` files of Google Maven).

- Classes (**verified (docs, sources 1.11.1)**): `SimpleCache(File, CacheEvictor, DatabaseProvider)`, `LeastRecentlyUsedCacheEvictor(long maxBytes)`, `StandaloneDatabaseProvider(Context)`, `CacheDataSource.Factory`.
  `NoOpCacheEvictor` is for a download cache that must not evict, so it is not used. The constructor with a `DatabaseProvider` stores the index in SQLite (`exoplayer_internal.db`). The constructor without it is deprecated.
- One `SimpleCache` for the folder, built once and kept by the application (`FlutterplayApplication.audioCache`). **Verified (sources)**: a second instance on the same folder throws `IllegalStateException("Another SimpleCache instance uses the folder: ...")`.
  The cache is built lazily, when the first data source is made. That runs on the loader thread of ExoPlayer, so the main thread never waits for it.
- Folder: `filesDir/audio-cache`, not `cacheDir`. The system can delete files of `cacheDir` when storage is low (**verified (docs)**), and `SimpleCache` keeps an index of its files. The system "Clear cache" button does not clear it. The app has its own button.
  **Verified (sources)**: the constructor deletes every file in the folder that it does not know, so the folder is for the cache only.
- The limit comes from the setting (Off, 256 MiB, 512 MiB, 1 GiB, 2 GiB, 5 GiB; default 512 MiB). The evictor has a fixed size, so the limit is read when the cache is built and a new limit applies at the next start (the rule of the cover cache, ANDROID_ARCHITECTURE.md section 9).
  "Off" (0) builds no cache. The data source then is the plain upstream.
  **Plan correction (O8):** the first plan did not know the fragment size. `CacheDataSink.DEFAULT_FRAGMENT_SIZE` is 5 MiB, so a cache smaller than a few fragments evicts a song soon after it writes it. The smallest limit of the Settings choice is 256 MiB, so this does not show. The test of the limit uses 1 MiB and short songs.
- Used size: `SimpleCache.getCacheSpace()` (Kotlin: `cacheSpace`, **verified (sources)**), the bytes of all spans on the disk.
- Cache key: the stream address has a new login salt on each request, so the address cannot be the key (ANDROID_ARCHITECTURE.md section 8). The key is `profile/song/limit-format`, for example `0f3a.../s0-0-0/128-mp3` (limit 0 and the server default format give `.../0-`).
  The profile id is the id of the server profile of the core. The limit and the format are the stream quality of the core at the time of the request. The server sends other bytes for each pair, so they are part of the key.
  **Decision D6 as built:** the core gives the key. `LoadRequest.cache_key` and `NextTrack.cache_key` are new fields of the platform trait (`flutterplay-platform`), and the controller sets them from a new `CacheKeyProvider` (`Shared::cache_key` in `stream_urls.rs`).
  UniFFI: `LoadSpec.cache_key` and `NextTrackSpec.cache_key`. The key is empty for a local file, for a stream that starts at an offset (`seek_url`), for a radio station, and in a group. mpv and the group player ignore the field.
  The player sets `MediaItem.Builder.setCustomCacheKey(key)` (**verified (sources)**: the method exists, its documentation says "only used for progressive streams", and `ProgressiveMediaPeriod` puts the key in `DataSpec.Builder.setKey`; the streams of a Subsonic server are progressive). With no key the player sets none.
- **Plan correction (O8):** the plan said that a stream with no key needs "a separate non-caching factory (guess)". The cause is different. `CacheKeyFactory.DEFAULT` uses `dataSpec.key` when it is set, **else the address** (**verified (sources)**). A request without a key through a `CacheDataSource` would then be stored under its salted address,
  and the entry would never hit and would only use space. `AudioCache.wrap` therefore routes by the key: a request with a key goes through the `CacheDataSource`, every other request goes straight to the upstream (the class `KeyedDataSource`, tested by `AudioCacheTest.aStreamWithoutAKeyIsNotCached`).
- The cache wraps the upstream OkHttp factory only. `DefaultDataSource` sends a `file` address to `FileDataSource` before it asks the upstream, so a local file never goes through the cache (**verified (test)**: `aLocalFileNeverWritesToTheCacheEvenWithAKey`).
  The plain-HTTP interceptor stays in the OkHttp client under the cache, so the cache holds only data from confirmed origins. `FLAG_IGNORE_CACHE_ON_ERROR` makes a read error of the cache fall back to the upstream (**verified (sources)**: the flag exists).
- "Clear audio cache" and the sign out call `AudioCache.clear()`: `SimpleCache.removeResource(key)` for each key of `getKeys()` (**verified (sources)**; `getKeys()` returns a copy). **Plan correction (O8):** the plan said "`release()`, delete the folder, build again (guess)". That is not needed, and a player that holds the old `SimpleCache` would then read a released object (`checkState(!released)`).
  The object stays, and no data source has to change. **Verified (test)**: after the clear the cache has no key and no byte, and the next play loads from the server and plays.
- Offline mode: the core gives no stream address in offline mode (F8), so a song that only the cache holds does not play offline. The cache is not a pin.
- A transcoded stream has no known length when the server does not send one. A cache with an unknown length cannot say that a song is complete, so such a song may be requested again. This follows from `CacheDataSource` and is **not tested against Navidrome** (the fake server sends a length for its streams).

Tests (`AudioCacheTest`, 9 cases, and `SettingsTest`): the second play of a song makes no `stream` request, also with a new address; a seek inside a cached song makes no request; two keys do not share data; the limit evicts the song that was not used for the longest time;
a stream without a key and a file with a key write nothing; "clear" empties the cache and the next play loads from the server; "Off" holds nothing; the core gives a key that ends with `/song/0-` and holds no login token, and the second play of the song makes no request;
the Settings rows write the limit and clear the cache; the sign out empties the cache. The Rust tests are `the_cache_key_goes_with_a_plain_stream_and_with_its_next_file_only` (controller: stream, next file, offset stream, local file),
`the_load_of_a_stream_has_the_key_of_the_audio_cache_and_a_local_file_has_none` (handle, with the fake server and the stream quality), and the bridge test of `player.rs`.

### 13.3 Covers and metadata offline

Done in milestone O9 (`CoverInterceptor.kt`, `CoverImage.kt`, `CoverLoader.kt`).

- Metadata (titles, albums, artists, playlists) is in the library cache (SQLite, **verified (code)**). The lists read it with no network. No work is needed.
- Covers: the downloader stores the cover of each pin at 512 px (F13). **Plan correction (O9):** the plan said "a `Fetcher` or a `Mapper`". A Coil `Mapper` is not a suspend function, and the call `cover_offline_file` is. A `Fetcher` cannot hand the request on to the network fetcher.
  So the app uses a Coil `Interceptor` (**verified (sources of Coil 3.6.3)**: `Interceptor.intercept` is `suspend`, `Chain.withRequest` replaces the request, and the engine, which maps, reads the memory cache, and fetches, runs after the interceptors of the app).
  A request carries `CoverData` (cover id, size, and a function that asks the core for the address). The interceptor makes one of two requests from it:
  - A `File` (the built-in Coil support for `java.io.File`, **verified (sources)**), when the core has a file for the cover and the app is offline, or the size is 512 px or less.
  - The address of the server, else. In offline mode this request has `networkCachePolicy(DISABLED)`. **Verified (sources, test)**: `NetworkFetcher` then sends the header `only-if-cached` and reads the disk cache of Coil only, so a cover that the app saw while it was online stays, and any other cover fails at once with no request.
- **Decision on D9 (O9):** online, a request for more than 512 px (the player cover on a dense screen) goes to the server and is sharp. In offline mode the 512 px file serves all sizes, and the player cover scales it up. The look of the scaled cover is a **guess** that the user shall judge on the phone.
- The interceptor asks the core only while at least one pin exists (`CoreSession.pins`), because the engine reads the memory cache after the interceptors and the question costs a call to the runtime of the core.
- **Defect found by the test (O9):** the call must run on `Dispatchers.IO`. Coil can run an interceptor with an unconfined dispatcher. UniFFI resumes a suspended call in the callback on the thread of the core. The coroutine then polls the next future on that thread, inside the callback, and ART aborts the process ("attempting to detach while still running code", `DetachCurrentThread` of JNA). `withContext(Dispatchers.IO)` makes the resume go through a dispatcher.
  The same risk exists for every UniFFI call that code makes from an unconfined coroutine. The existing calls run in `viewModelScope` and in `Dispatchers.Default` scopes.
- The memory and disk cache keys stay (`server, cover id, size`, from `CoverImage` and `loadCoverBitmap`). Both sources give the same picture, so they share the keys.
- Without an offline cover and without a Coil cache hit, the cover shows the placeholder of the app. No error message.
- Lyrics: out of scope. The downloader loads them for the desktop app (F13). The Android app ignores them.
- The colour source "Album art" and the cover of the media notification use `loadCoverBitmap`, so they use the same interceptor and work offline for pinned songs.

### 13.4 Scrobbles and writes while offline

- The core already queues plays, favourites, ratings, and the play queue in the write queue (F15, FEATURE_PARITY.md section 9, "Done"). The Android app needs no new logic.
- The offline bar shows the number of waiting writes: `WriteQueue::pending_count` (**verified (code)**, includes scrobbles). **Plan correction (O3):** the count is in `SessionState.pending_writes` already, and the core sends a session update when it changes. So the number is a new field of `SessionView` (`pending_writes`), and the `Offline` update has no new field.
- A scrobble keeps the time of the start (**verified (code)**, the test `a_play_while_offline_waits_in_the_write_queue`).
- **Verified (test O9, `OfflineEndToEndTest`)**: a favourite and a play of a pinned song while the app is in the automatic offline mode give 2 waiting writes after 2 s and 3 after the scrobble counts (the song has 32 s, so the scrobble counts after 16 s of play). The bar shows "3 changes wait for the server." The third write is the scrobble.
  The count after 2 s has the favourite and one write of the play (the test does not tell which). After the network returned and the probe passed, the count went to 0, the server got the scrobble with the time of the start of the song (within 5 s of the start of the play, the sending was about 35 s later), and the star.
  A scrobble needs a song longer than 30 s and half of it played, so the fake server got the option `--song-seconds` (the length of a song in the library, default 200).
- The "Scrobble" switch and the private mode are not part of this feature (FEATURE_PARITY.md priority 12).
- The queue sends the writes when the app goes online. When the process stays dead, the writes wait in SQLite until the next start. No job is needed (decision D7).

## 14. Process and start

- At the start, in this order: TLS verifier, paths, `CoreHandle.start`, `set_offline_settings` (folder default, chosen, quality from DataStore), `set_offline_mode(manual)` from DataStore, `set_stream_quality`, `set_download_network_allowed`, `set_download_limit`.
- The core opens the offline store when the session opens and resumes the files by itself (**verified (code)**, `OfflineManager::start`, `set_server`). The app then sees `Downloads` and schedules the job (section 9.2).
- Sign out: `forget_server` clears the pins (they are in the library of the profile) and the cache of the profile. **Plan correction (O3):** the core did **not** delete the downloaded files. They are in `<offline folder>/<profile id>`, outside `data_dir/<profile id>`. `forget_server` now deletes that folder too (**verified (test)**, `the_folder_stays_over_a_sign_out_and_the_sign_out_deletes_the_files`). The same test checks that the folder setting stays in the core over a sign out. The app also clears the audio cache and the offline job.

## 15. Milestones and tests

Each milestone ends with a commit. All builds and tests run on the remote builder (MOBILE_TESTING.md). The order puts the two defects (F7 and the Wi-Fi gate) before any screen.

| # | Milestone | Content | Tests |
|---|---|---|---|
| O0 | Check | Confirm F19: a core test with the Android crate config that pins an album on the fake server and downloads it | Rust test in `flutterplay-android/src/offline_tests.rs` (the crate is a `cdylib`, so an integration test in `tests/` cannot link it): pin, wait for the files, play a song, the player gets the path of the file |
| O1 | Redirect policy | Section 10 | `flutterplay-offline/tests/redirects.rs` (five cases, http), `flutterplay-api/tests/redirects.rs` (two new cases with TLS, and the old cases still pass) |
| O2 | Local playback | Section 13.1 | Instrumented test `LocalPlaybackTest` (7 cases): a WAV file plays by path; a name with `#`, `?`, `%`, a space, and a non-ASCII letter plays; a seek inside a file; local to local; stream to local; local to stream; a missing file gives the error `IO_FILE_NOT_FOUND` and the next load plays. JVM test `MediaAddressTest` (3 cases) of the path to address rule |
| O3 | UniFFI surface | Section 12 without O4 items. Update FEATURE_PARITY.md (F2). Free space call | Rust tests in `offline.rs`, `notices.rs`, and `offline_tests.rs` (each command reaches the core; `pins()` rows; `playable_only` in lists and in the song ids of `play_list`; the update cases; `FolderChoiceNeeded` has no message; sign out deletes the files); instrumented `OfflineCoreTest` (2 cases, the bindings and `statvfs` on Android). No Kotlin JVM test: the Kotlin side of O3 only forwards the values |
| O4 | Core gates and limit, and the first download in the app | **Re-scoped (plan correction):** the first plan had the core part only. The user asked that O4 ends with a download that works in the app (pin, progress, notification, play with no server). So O4 has the core part (`SetDownloadNetworkAllowed`, `StopReason::Metered`, `SetDownloadLimit`, `PinError::OverLimit`) and a thin vertical slice: the start sequence of section 14 (folder, network rule, limit), the toggle "Available offline" in the album and the playlist screens (with the state and the progress ring), the download job and its notification with "Pause" and "Resume" (the main part of O7), and the settings `downloadWifiOnly` and `downloadLimitGib` without a screen. O5 keeps: menu items, the player row, state icons on rows and tiles, badges, the remove dialog. O6 keeps: the screens and the rows of the settings, "Download now". O7 keeps: the tests of stops and restarts of the job, and the denied permission | Rust tests: four gate combinations (and the pause order); a file in transfer when the gate closes; the limit refuses a pin that is too big; the limit counts songs that other pins already hold only once; the limit deletes nothing; the handle (`Metered`, `OverLimit`). JVM `OfflineRulesTest` (6 cases). Instrumented `DownloadFlowTest` in two phases (`tools/mobile/check-offline-download.sh`): pin on a metered network (the downloads wait), turn the rule off, see the notification, all files come, stop the fake server, play the downloaded song |
| O5 | Pin UI | Section 4.1 and 4.2: menu items, toggle button, player row, state icons, badges, remove dialog, messages for pin errors | Instrumented UI tests with the fake server: pin an album, the check mark follows at once, the badge shows, a failed pin (error 70) resets the check mark and shows the message; contrast test of the new colour pairs for all schemes (extend `ColorSchemesContrastTest`) |
| O6 | Downloads screen, settings, offline bar | Sections 4.3 to 4.7, 11 (manual mode, DataStore, auto switch call), offline lists | UI tests: the screen lists pins and removes one; "Download all again" dialog; the settings write the quality and send it to the core; manual offline persists over a restart; the bar shows and "Go online" works; lists in offline mode show ready songs only and "Play" queues only those; disabled controls show the message. Layout test at 412 by 915 dp (the toggle button row, guess of section 4.1) |
| O7 | Job and notification | Sections 9.2, 9.3, 4.8, 14 | Instrumented tests on the emulator: the job starts by `adb shell cmd jobscheduler run -f`; the notification shows progress and "Pause" works; `cmd jobscheduler timeout` stops and the downloads resume; a kill of the process resumes the `.part` file at the next start; a metered network (`NetworkMeter.forceMetered`) holds the downloads and the job constraint is set; the notification with the permission denied |
| O8 | Audio cache | Section 13.2 | Instrumented tests: the second play of a song makes no `stream` request (the fake server logs requests, `streamCalls`); a seek stays in the cache; two songs with different quality keys do not share data; the limit evicts; "Clear audio cache" works and playback still works; a local file never writes to the cache; a transcoded seek stream is not cached |
| O9 | Offline end to end | Sections 4.6, 11, 13.3, 13.4 | End-to-end test: pin an album, stop the fake server, the app goes automatic offline after 3 failures, lists show the pin, covers load from files, a favourite and a scrobble wait and the bar shows "2 changes wait"; start the fake server, `SetOfflineMode(false)` is sent, the writes go out with the time of the start. A manual offline start is not left by the network callback |

Quality gates for every milestone: no new text in code outside `strings.xml`; no server address, login, or token in a log line; the contrast tests pass; the release build (R8) plays and downloads (`tools/mobile/check-release.sh`).

Status of the milestones:

| # | Status |
|---|---|
| O0 | Done. F19 holds. The test waits for the files on the disk, because `CoreHandle` does not send the `Downloads` update yet (O3) |
| O1 | Done. `retry_failed` has no rule for a blocked redirect (section 10, item 4) |
| O2 | Done. A missing file does not make the queue go on (section 13.1). The 7 cases of `LocalPlaybackTest` fail with the old factory (checked) |
| O3 | Done. Exports 8 commands, 4 queries, `playable_only`, 2 updates, and 4 notices (section 12). Plan corrections: `ConfirmFolder` and the `OfflineSettings` update are not exported; one path for a failed pin; `pending_writes` is a field of `SessionView`; `ForgetServer` did not delete the files and now does (section 14). A test with a poll without tokio found that `offline_free_bytes` needed `Core::on_runtime` |
| O4 | Done. The first download works from end to end in the app (section 15, row O4). The emulator has a mobile network that the system calls metered, so the test also shows the Wi-Fi rule and the job constraint at work |
| O5 | Done. Menu item in the song menu, row with a switch in the overflow sheet, state icons on song rows (album detail and all lists), badge on the album tile, icon on the playlist row, the dialog of the remove (`RemoveOfflineDialog`, used by O6), the texts of the pin errors, and the text of `OfflineNotPossible`. New core call `all_song_states` (one query for the icons of all rows; the plan had `song_states(ids)` only). Plan corrections: section 4.1 (menus of album and playlist, dimmed item), section 4.2 (playlist icon), and the release check below. Tests: `PinUiTest` (7 cases), `RemoveOfflineDialogTest` (1 case), `OfflineRulesTest` (new cases), `ColorSchemesContrastTest` (new pairs). **Release check (O5, plan correction):** a test of the download in the R8 build as an instrumented test cannot run. A build type with minify on and `testBuildType` makes the test APK use the classes of the app, and R8 removes the library classes that only the tests use (`androidx.tracing.Trace`, then `kotlin.jvm.internal.Lambda`). Rules that keep them would change the R8 result, so the test would not check the release. The Android page on testing optimized builds says to test a release build with UI Automator. So `tools/mobile/check-release.sh` (UI Automator, the signed release APK) now also pins the album and waits for the state icon of a song row. The transfer of the files in the R8 build needs the rule "Download only on Wi-Fi" off, because the emulator has a metered mobile network. The switch comes with the settings page of O6, so O6 adds the full download to `check-release.sh` |
| O6 | Done. The screen "Downloads" (`DownloadsScreen`: status rows, pause button, "Try again", "Download now", pin rows with the remove button and the dialog, footer with the used and free space, empty text), the destination `Destination.Downloads` and the tab `Tab.Downloads` (the eighth tab, off by default, so it shows in the More menu), the card and the page "Downloads" of Settings (`DownloadsPage`), the offline bar (`OfflineBar`), `playable_only` in all lists (`CoreSession.visible`), the offline texts of empty lists, and the controls that need the server. **Plan corrections (O6):** (1) the screen has the title under the top row, like the other screens of the app (the plan put the title in the top row). (2) The audio cache rows of section 4.4 stay for O8: the cache does not exist yet. (3) "Download all again…" is not disabled in offline mode. It looks dimmed and a tap shows the message, as section 4.7 says (section 4.4 said "disabled"; the two sections disagreed). With no pin the button is disabled. (4) A disabled Compose control takes no tap, so the offline gate (`rememberOfflineGate`) shows the message for the controls that the UI owns ("New playlist", the pull to refresh of Home, "Download all again…"). The playlist writes go to the core, which sends the same message. (5) The notice `GoOnlineFailed` is new: the core sends `Update::GoOnlineFailed` and the app showed nothing before. (6) "Download now" also drops the network constraint of the job (section 9.3). (7) The notification opens the screen "Downloads" with an extra of the intent (`MainActivity.EXTRA_OPEN_DOWNLOADS`). (8) The first choice of a format uses the stored bit rate, which is 192 kbit/s until the user changes it. Tests: `OfflineScreensTest` (8 cases), `SettingsRestartTest` (extended), `AccessibilityTest#theOfflineScreensPass`, `OfflineRulesTest` (new cases), `AppSettingsTest` (new keys). **Release check (O6):** `tools/mobile/check-release.sh` turns the rule "Download only on Wi-Fi" off on the page "Downloads" and waits until the used space shows the three downloaded files, in the R8 build |
| O7 | Done. Tests: `OfflineJobTest` (9 cases, `tools/mobile/check-offline-job.sh` runs the four groups): run by the shell, pause and resume by the notification, the constraint follows the rule, timeout, a stop for a lost constraint, a stop while the app is hidden, the denied permission, SIGKILL, and `am force-stop`, with the restart. **Plan corrections (O7):** (1) the action intents of the notification were implicit and never reached the receiver (fixed). (2) The retry of the system after a stop does not start, so the app schedules the job again (section 9.2, item 5). (3) The fake server got four controls (`serveSongFiles`, `rangeSupported`, `songFileBytes`, `fileBytesPerSecond`) and the `streamCalls` log has `range` and `status`, so a file can be slow and a `.part` file and its range request can be tested. Not tested: the button "Stop" of the Task Manager itself (no adb command presses it; `am force-stop` is not the same, see section 8) and a kill by low memory other than SIGKILL |
| O8 | Done. The audio cache (section 13.2): `AudioCache`, the key from the core (`LoadRequest.cache_key`), the Settings rows, and the clear at the sign out. Tests: `AudioCacheTest` (9 cases), `SettingsTest` (2 new cases), `AppSettingsTest`, and 3 Rust tests. **Plan corrections (O8):** (1) a request without a key is routed past the cache (the default key is the address). (2) "Clear" removes the resources, it does not release the cache. (3) The fragment size of 5 MiB sets a floor for a useful limit. (4) The labels of the cover cache say "Cover". The guesses of section 13.2 are verified |
| O9 | Done. The cover interceptor (section 13.3), the end-to-end tests (`OfflineEndToEndTest`, 3 cases), and the fake server controls `unreachableMs` and `--song-seconds`. **Plan corrections (O9):** (1) an `Interceptor` instead of a `Mapper` or `Fetcher` (section 13.3). (2) The core call of the interceptor runs on `Dispatchers.IO`, because an unconfined coroutine aborts the process. (3) Online, the file serves only sizes up to 512 px. (4) The loss of a server cannot come from airplane mode on the emulator (adb reverse), so the server stops itself. (5) The automatic switch sends no command on a loss of the network (D8): the result and its limit are in section 11. The test of the real change of the network uses airplane mode |

## 16. Verified and guess (summary)

| Item | Status |
|---|---|
| The core makes the downloader and the manager by itself (F1) | Verified (code). Run with the Android crate configuration: verified (test O0). Run on a device: O7 |
| Redirect gap in the downloader (F14) | Verified (code). Closed in O1 (tests) |
| Bare path and OkHttp only in `ExoAudioPlayer` (F6, F7) | Verified (code). Closed in O2 |
| Offline gate shared with the network rule (F11) | Verified (code) |
| Offline mode constants and `SetOfflineMode` rule (F9, F10) | Verified (code) |
| UIDT job: API, permission, notification call, stops, exempt from quotas, no Jetpack API | Verified (docs) |
| WorkManager long-running worker uses a foreground service and can use the job quota (Android 16) | Verified (docs) |
| `dataSync` time limit in hours | Not verified |
| App-specific storage: `filesDir` is not evicted, `cacheDir` can be, no permission, removed at uninstall | Verified (docs) |
| `StorageManager.getAllocatableBytes` for free space | Verified (docs). Not planned as the main source |
| `SimpleCache` singleton, `CacheDataSource.Factory`, `StandaloneDatabaseProvider`, `NoOpCacheEvictor` is for downloads | Verified (docs) |
| `DefaultDataSource` file routing, `MediaItem.Builder.setUri(String)`, `ERROR_CODE_IO_FILE_NOT_FOUND` | Verified (docs, sources of Media3 1.11.1) and tested in O2 |
| `LeastRecentlyUsedCacheEvictor(long)`, `MediaItem.Builder.setCustomCacheKey`, `SimpleCache.getCacheSpace`, `removeResource`, `getKeys`, the exception for a second instance on a folder | Verified (sources of Media3 1.11.1, O8) and tested on the emulator |
| `NetworkMeter` rule for metered networks | Verified (code and docs) |
| UIDT job and its notification with `POST_NOTIFICATIONS` granted | Verified (test O4, emulator). With the permission denied: verified (test O7): the job runs, no notification shows |
| The job constraint `NOT_METERED` holds the job on a metered network | Verified (O4, `dumpsys jobscheduler`: the constraint CONNECTIVITY was not satisfied). The retry after a stop: **wrong** (O7), the system does not run the retry. The app schedules the job again (section 9.2) |
| `statvfs` free space on Android | Verified (test O3, emulator) |
| Search with `playable_only` | Guess (O6) |
| Layout of the action row | Verified (test O5). The row has four buttons, not five |
| Scaled-up 512 px cover in the player (offline only) | Guess: the pixels were not judged by eye. The test checks the source of the pixels, not their look |
| Offline cover through a Coil interceptor, file for size up to 512 px or offline, disk cache only offline | Verified (sources of Coil 3.6.3) and tested (O9) |
| `SetOfflineMode(false)` on a real return of the network, only in automatic mode | Verified (test O9, airplane mode on the emulator) |
| Time until the automatic mode after a loss of the network while only a song streams | Not measured. About 45 s by the rule of 3 failures at the interval of the queue write |

## Decisions to confirm

Each decision has a default. The default is the recommendation. Change a default before milestone O5, because the screens depend on it.

1. **D1: Download engine.** Recommendation: use the Rust downloader of the core, inside a user-initiated data transfer job. Do not build a Kotlin engine and do not use WorkManager.
2. **D2: Storage folder.** Recommendation: fixed `filesDir/core/offline`, with no folder choice on Android. Add a choice only if a phone with an SD card needs it later.
3. **D3: Wi-Fi only.** Recommendation: on by default. The rule is "the network is not metered", the same as the Wi-Fi group of the stream quality.
4. **D4: Override of Wi-Fi only.** Recommendation: the action "Download now" in the status row lets the user download on the metered network once, with the setting unchanged.
5. **D5: Download limit.** Recommendation: add it in the core, default "No limit", checked at the pin with the original sizes, never deletes files.
6. **D6: Audio cache key.** Recommendation: the core adds a `cache_key` to the load request (server, song id, quality). Cache folder `filesDir/audio-cache`, default 512 MiB, "Off" allowed.
7. **D7: Writes while offline.** Recommendation: no extra job. The core sends the queued scrobbles and writes when the app is online again, at the next start if the process died.
8. **D8: Automatic switch.** Recommendation: keep the core rule (3 failures, probe every 30 s). The app only calls `SetOfflineMode(false)` when a network returns in the Automatic state. Add a faster "no network" switch only if the user asks.
9. **D9: Offline covers.** Recommendation: use the 512 px cover of the downloader through a Coil mapper, also for the player cover (scaled up).
10. **D10: Entry to the screen.** Recommendation: the tab "Downloads" is off by default and shows in the More menu, plus the Settings card, the offline bar, and the notification. No new tile on Home or Library.
