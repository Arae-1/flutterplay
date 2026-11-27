<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay for Android: product and UX design

This document defines what the Android app of flutterplay looks like and how it behaves.
A reader who builds the user interface shall find all decisions here.
The technical decisions are in [ANDROID_ARCHITECTURE.md](ANDROID_ARCHITECTURE.md).

Related files:

- `images/`: renders of every screen (light mode). `images/dark/`: renders in dark mode.
- `mockup/flutterplay-android-mockup.html`: the interactive mockup. Open the file in a browser.
  It needs no network, except for the font Roboto Flex. Use the controls at the top to change mode and colour scheme.

How to read the images:

- Each image shows a phone of 412 by 915 dp. The scale is 0.7913 pixels per dp.
- The images show layout, order, and proportions. They do not show exact text sizes.
  Use the Material 3 type roles (section 9) for text.
- All names, covers, and server data in the images are invented.

## 1. Scope of version 1

Version 1 has the core features of Navidrome and no other features.

In version 1:

- Sign in with server URL, user name, and password. A plain-HTTP warning with a confirmation for each URL.
- Home with shortcut tiles and album rows (recently played, frequently played, random).
- Library: Artists, Albums, Songs, Genres, Playlists, Favourites.
- Search.
- Queue management.
- Mini player (a floating pill) and full-screen player.
- Detail screens for album, artist, and playlist.
- Settings.

Not in version 1. Do not build the user interface for these (lyrics and ReplayGain were in this list at first. They are built now: sections 7.8.1 and 7.11):

- Group playing.
- Equalizer.
- Crossfade.
- Download and offline UI.
- Scrobble UI.
- Radio, bookmarks, and any feature that Navidrome does not have.

## 2. Platform and distribution

- Phone only. No tablet, foldable, TV, or Wear layout.
- Light, dark, and system modes. An optional pure black background in dark mode.
- Minimum SDK 36 (Android 16). Target the newest stable SDK (37 on 2026-11-25).
- Distribution: sideload only. No store listing and no update service.
- Application ID: `local.arae.flutterplay`.
- Target devices: Pixel 10 Pro and Pixel 6 Pro, both with GrapheneOS.
  The app shall not need Google Play services or any other Google service.
- The look is native Material 3 Expressive. The app does not copy the look of the desktop app.

## 3. Rules for the text in the user interface

- Do not write marketing text. A utility does its task and nothing more.
- Do not show permanent text that explains an element that a user needs to know only once.
- Use a tooltip only when an icon alone is not clear.
- Use short labels. Use the same word for the same thing in all screens.
- An error message says what went wrong and what the user can do.

## 4. Numbers (dp)

These numbers come from the mockup. The mockup is drawn for a phone of 412 by 915 dp.
Use real window insets for the status bar and the gesture area. The values of 24 dp are only the typical values.

| Item | Value |
|---|---|
| Reference phone | 412 by 915 dp |
| Status bar (typical) | 24 dp |
| Gesture area (typical) | 24 dp |
| Bottom bar height | 56 dp |
| Mini player pill height | 56 dp |
| Mini player pill: gap above the bottom bar | 8 dp |
| Mini player pill: side margin | 8 dp (width 396 dp on a 412 dp phone) |
| Mini player pill: corner radius | 20 dp (not fully round) |
| Mini player pill: cover | 40 dp square, inset 8 dp from the left, top, and bottom edge, 12 dp corner radius (20 dp minus 8 dp) |
| Mini player pill: key centres | 44 dp apart |
| Mini player pill: hit area of a key | 48 dp wide (overlap of 4 dp with the next key) |
| Mini player pill: icon size | 24 dp |
| Mini player pill: play key | 40 dp filled shape, 14 dp corner radius |
| Mini player pill: progress fill | full pill height (56 dp), from the left edge, right end with a 4 dp corner radius |
| Mini player pill: title block width | about 154 dp (pill 396 dp, minus 8 dp left padding, cover 40 dp, gap 12 dp, four keys of 44 dp, 6 dp right padding) |
| List bottom padding | 66 dp (the pill covers 64 dp of the list end) |
| Content area in the layout | 915 - 24 - 24 - 56 = 811 dp |
| Content area clear of the pill | 747 dp |
| Player top bar | 48 dp |
| Player cover | square, up to 372 dp wide, 20 dp corner radius |
| Player side margin | 20 dp on the left and on the right (cover and panel) |
| Player panel | top corners 44 dp. Padding: 26 dp top, 20 dp sides, 14 dp bottom |
| Player progress line (full-screen player only) | 30 dp high, stroke 6 dp, wave length 30 dp, wave height about 4 dp |
| Player five-button cluster | quiet keys 50 dp, round previous and next 66 dp, play key 131 by 81 dp |
| Player chip | 32 dp high, 8 dp gap |
| Expanded player cover | 104 dp square, 16 dp corner radius |
| Screen side margin (lists, tiles) | 24 dp |
| Tile (Home and Library) | 108 dp high, 12 dp gap, 20 dp corner radius |
| Album cover in a row | about 164 dp square, 20 dp corner radius |
| Settings card | corner radius 24 dp on the first and last card, 8 dp between |
| Touch target | 48 dp at least. Use the pill rule above only for the pill keys |

Values that the table does not give come from the default values of Material 3 components.

## 5. Navigation

![Bottom bar and mini player pill](images/bottom-bar-and-pill.png)

### 5.1 Bottom bar

- Height 56 dp. The bar shows the tabs that the user chooses and a More button at the right end.
- The active tab shows its icon and its label in a pill (secondary container colour).
  The other tabs show their icons only.
- Default tabs: Home, Library, Search, Queue.
- The More button opens a menu with the hidden tabs. Default content: Playlists, Favourites, Settings.
- The user can choose which tabs show and the order of the tabs (section 7.11).
  The bar shows 2 to 4 tabs. The More button shows when at least one tab is hidden.
- The bar uses the colour `surface-container`.
- Every screen of the five main tabs shows the bottom bar. A detail screen (for example an album) keeps the bar.
  The full-screen player and the settings sub-screens do not show the bar and the pill.

### 5.2 Mini player pill

- A floating pill with a soft shadow. It floats 8 dp above the bottom bar. It shows only when a song is loaded.
  The pill is 56 dp high and has a corner radius of 20 dp. The corners are concentric: inner radius equals outer radius minus inset
  (the cover is inset 8 dp, so its radius is 12 dp).
- Content from left to right: cover, title and artist (one line each, they truncate at the end),
  previous, play or pause, next, favourite (a heart). The heart is at the right end.
- The pill has no queue button and no stop button.
- Key centres are 44 dp apart. Each key has a hit area of 48 dp. The hit areas overlap by 4 dp.
- The play key is a filled shape (colours `primary` and `on-primary`). The other icons use `on-surface` (see section 5.3).
- Progress is the fill of the pill background (see section 5.3). The pill has no separate progress line and no wave.
  The setting "Progress fill" can turn the fill off.
- A tap on the pill (outside the keys) opens the full-screen player. A swipe up on the pill does the same.
- The pill covers the last 64 dp of a list. Each list has a bottom padding of 66 dp so that the last item scrolls clear.
- The content area numbers are in the table of section 4.

### 5.3 Progress fill of the pill

The pill shows playback progress by filling its background from the left edge. This is display only.
A tap anywhere on the pill (outside the keys) opens the full-screen player. The user seeks only in the full-screen player.

- Track: the pill surface, colour `surface-container-high`.
- Fill: the colour `primary` at 30 percent over the track in light mode, and at 25 percent over the track in dark mode.
  In Compose: `primary.copy(alpha = 0.30f).compositeOver(surfaceContainerHigh)` (light) and `alpha = 0.25f` (dark).
  This is a tonal colour of the active colour scheme, so it follows all three colour sources.
- The fill spans the full height of the pill (56 dp). It starts at the left edge and ends at `progress * pill width`.
  Clip the fill to the shape of the pill (corner radius 20 dp). The left end then follows the pill corners, behind the cover.
  At 0 percent the fill is not visible. At 100 percent the fill covers the whole pill and the pill shape clips its corners.
  The right end of the fill is a straight edge with a corner radius of 4 dp. A fully rounded end looks like a second pill inside the pill.
- Draw order from bottom to top: track, fill, cover, title and artist, the four keys.
  The cover, the text, and the keys draw above the fill.
- All text and icons on the pill use the colour `on-surface`, on the track and on the fill. The play key keeps its filled shape
  (colours `primary` and `on-primary`).
- The fill moves with the playback position. Update it at most 4 times each second. Draw it with a draw modifier
  (`drawBehind`), not with a recomposition of the pill.
- The setting "Progress fill" (Settings, Bottom bar) turns the fill off. Then the pill shows the track colour only.

Contrast numbers (WCAG, computed for the tones of the mockup; the minimum over the two modes is in the last column):

| Colour source | Mode | Text on track | Text on fill | Play key shape vs fill | Play key shape vs track | `on-primary` on `primary` |
|---|---|---|---|---|---|---|
| Seed colour | light | 13.89 | 8.05 | 5.22 | 9.02 | 11.64 |
| Seed colour | dark | 11.37 | 6.80 | 4.12 | 6.89 | 7.43 |
| Wallpaper | light | 13.95 | 9.42 | 3.12 | 4.62 | 5.66 |
| Wallpaper | dark | 11.11 | 5.56 | 5.28 | 10.55 | 7.01 |
| Album art | light | 13.93 | 8.69 | 4.05 | 6.50 | 8.19 |
| Album art | dark | 11.26 | 6.20 | 4.67 | 8.48 | 7.60 |

- Every text ratio is 5.56 or higher (the rule is 4.5). The play key shape is at least 3.12 against the fill (the rule for
  shapes is 3.0). The weakest case is the wallpaper colour in light mode. The key also keeps its filled shape and its
  icon (`on-primary` on `primary`, at least 5.66), so it stays easy to see over the fill.
- The fill differs from the track by a luminance ratio of 1.48 to 2.00 and by its tint. Test these numbers again for every new
  colour scheme that the app builds. If a ratio fails, lower the alpha of the fill until all ratios pass.

## 6. Colour and theme

- The user can choose one of three colour sources:
  1. Wallpaper: the dynamic colour of the system.
  2. Seed colour: six preset colours and one custom colour (a colour picker with a hue slider and a hex field).
  3. Album art: the colours follow the cover of the song that plays now. The scheme changes with the song.
- The user can choose light, dark, or system mode. In dark mode the user can turn on a pure black background.
- The app builds the Material 3 colour roles from the source colour (primary, secondary, tertiary, the surface containers, and the error colours).
- Contrast rule: every text and icon on its background shall have a contrast ratio of 4.5:1 or higher (WCAG).
  The play key (colour `on-primary` on `primary`) shall meet this ratio in light mode, in dark mode, and for all three colour sources.
  Test this pair for every new scheme that the app builds. If the pair fails, darken or lighten `primary` until it passes.
- The images show the seed colour violet and the wallpaper colour green.
  The mockup also has an album-art scheme (orange). Use the three colour sources of the mockup controls as test cases.

## 7. Screens

### 7.1 Sign in

![Sign in](images/sign-in.png)

- Fields: Server address, User name, Password. The password field has a toggle to show the text (an eye icon; the mockup draws a three-dot icon).
- A button "Sign in" fills the width. It is disabled while a field is empty.
- If the address starts with `http://`, a warning card shows: "Connection is not encrypted. This address uses HTTP.
  Your password travels as plain text." The card has a check box "Connect anyway".
  The button stays disabled until the user checks the box.
- The app stores the confirmation for that address (scheme, host, and port). The app asks again when the address changes.
  The user can remove the confirmation in Settings, Server.
- An address that starts with `https://` shows no warning.
- When the address is on the local network, the system asks for the permission "Nearby devices" (local network access)
  before the first connection. If the user refuses, an error tells the user to allow it in the app settings.
- The app checks the server and the login (ping and authentication). Errors show under the fields:
  wrong user or password, server not reachable, certificate not trusted.
- On success the app shows Home. The password goes to the secret store (see ANDROID_ARCHITECTURE.md).

### 7.2 Home

![Home](images/home.png)

- Top row: icons for Search, Settings, and the account (the server and the user). Under it the title "Home".
- A grid of shortcut tiles. Each tile has an icon and a label. Default tiles: Albums, Artists, Songs, Playlists, Favourites, Random.
  The user can turn tiles on and off and set 2, 3, or 4 columns (section 7.11).
- Under the grid: the sections "Recently played", "Frequently played", and "Random albums". Each section has a title,
  a text button "See all", and a horizontal row of album covers (cover, album name, artist).
  The user can turn each section off (section 7.11).
- A pull down refreshes all sections.
- A tile opens the list that its name says. "Random" opens a list of random albums with a refresh button.
  "Recently played" opens the list of recently played albums.

### 7.3 Library

![Library](images/library.png)

- The title "Library". The grid shows all 8 tiles: Albums, Artists, Songs, Genres, Playlists, Favourites, Recently played, Random.
  This screen ignores the tile choice of the Home grid.
- Under the grid: a row "Recently added" with newly added albums.
- The image shows the More menu open. The menu shows when the user taps the More button.

### 7.4 List screen (example: Artists)

![Artists](images/artists.png)

- Top row: back arrow, then a sort icon and a search icon at the right. Under it the title and the count ("86 artists").
- The list has letter headers. A row has a cover (rounded, 12 dp), a name, and a second line ("2 albums").
- Albums, Songs, Genres, Playlists, and Favourites use the same structure. Albums use a grid of covers (2 columns).
  Songs show a song row (cover, title, artist, duration, a more button).
  Favourites show three sections (Artists, Albums, Songs) in the same order as Navidrome.

### 7.5 Search

![Search](images/search.png)

- A search bar with a back arrow and a clear button. The keyboard opens when the screen opens.
- Filter chips: All, Artists, Albums, Songs. The filter chip All is on at first.
- The result list: a card with the best artist, then the sections Albums and Songs.
- The search starts 300 ms after the last key press. The server answers (search3).

### 7.6 Album, artist, and playlist detail

![Album](images/album.png)

Album:

- A large cover at the top with rounded bottom corners. A back button and a more button lie on the cover.
- Title (large), then a line: artist, year, number of songs, duration.
- Action row: a split button "Play" (the arrow opens: Play next, Add to queue), a shuffle button, a favourite toggle, a more button.
- Song list: a number (or the equaliser mark for the song that plays now), title, duration, and a more button.
  The song that plays now has the colour `primary-container`. Multi-disc albums show a header for each disc.
- The more menu of a song: Play next, Add to queue, Add to playlist, Favourite, Go to artist.

Artist and playlist detail use the Album layout. The mockup has no image for them.

The shuffle button of Album, Artist, and Playlist does two things at once. It turns the shuffle mode on, and it plays a random song of the list at once.
The queue then holds all songs of the list, and the play order starts with that song.
The queue panel of the player and the Queue screen show the shuffled order.
The button looks pressed while the shuffle mode is on. A press while the shuffle mode is on starts a new random song.
The user turns the shuffle mode off with the shuffle key of the player.

- Artist: the artist image on top, then the line "N albums". The action row has Play and Shuffle.
  Under it: a grid of albums (2 columns). Under it: "Top songs" when the server has data.
- Playlist: the cover (a mosaic of 4 covers or the playlist cover), the name, the owner, the number of songs, the duration, and the word "Public"
  when other users can see the playlist. The action row has Play, Shuffle, and the more menu.
  Only the owner of a playlist can change it. A playlist that has no owner in the cache counts as owned. For a playlist of another user the screen has no more menu,
  no drag handles, and no "Remove from playlist" entry.
  - The more menu of the owner: Rename (a dialog with the name in the field), Make public or Make private (the entry shows the action that a tap does),
    and Delete (a confirmation dialog with "Delete" and "Cancel"; after "Delete" the app goes back to the list).
  - Each song row has a drag handle at its start, in the style of the handle of the Queue screen. The user drags the handle up or down to reorder.
    The row jumps to its new place and the list shows the new order at once. A screen reader uses the actions "Move up" and "Move down".
    The menu of a song has "Remove from playlist" as its last entry.
  - A write that the server refuses shows a message (section 7.13).
- The list Playlists has a button "New playlist" ("+") in the top row. It opens the name dialog. The new playlist is private and empty.
  A row of a playlist of another user shows the owner after the number of songs ("3 songs · bob").
- "Add to playlist" (the menu of a song and the overflow sheet of the player) opens the picker. The picker lists only the playlists of the user, and "New playlist".
  After the songs are added, a message says so (section 7.13).

### 7.7 Queue

![Queue](images/queue.png)

- Title "Queue" and a text button "Clear" at the right.
- A line "Playing from Glass Orchard, 9 songs left".
- A button group with "Shuffle", "Modes", and "Save" (save the queue as a playlist). "Modes" opens the sheet of the play modes (section 7.10.1).
- Under the button group, a row of chips shows each play mode that is on (section 7.10.1, "State display"). The row has no chip when no mode is on.
- "Now playing": the current song on the colour `primary-container`.
- "Up next": a list. Each row has a drag handle, a cover, title, artist, duration, and a remove button.
  The user drags the handle to reorder. A tap on a row plays that song.
- The queue persists on the server (Subsonic play queue) and locally.

### 7.8 Full-screen player

![Player](images/player-light-seed.png)

Open the player with a tap on the pill. The player covers the whole screen. It has no bottom bar and no pill.

Top bar (48 dp):

- Left: a button to collapse the player (chevron down). It returns to the pill.
- Centre: the text "album name, year" (for example "Glass Orchard 2023"), in the colour `primary`. The text is a label only.
- Right: the overflow button (three dots). It opens the overflow sheet (section 7.10).

Cover zone:

- The cover is a square with a corner radius of 20 dp. It is up to 372 dp wide.
  It keeps a margin of 20 dp on the left and on the right. It has no overlap with the panel.
- The cover is centred in the space between the top bar and the panel. The cover has no unusual shape.

Panel (a tonal panel, colour `surface-container-high`, rounded top corners). From top to bottom:

1. Title row. The title is large (one line). The heart (favourite) is at the right end of the same row.
2. One line with the artist and the album, both as links. The artist link opens the artist. The album link opens the album.
3. Wavy progress with the elapsed time at the left and the remaining time at the right (with a minus sign).
   The user drags on the line to seek. The line is wavy while the song plays and flat while it is paused.
4. The five-button cluster in one row: shuffle, previous (round), play or pause (a wide pill), next (round), repeat.
   Shuffle and repeat are quiet icon buttons. They show the active state with the colour `primary`.
5. A chip row that scrolls to the side. The right end fades out. The chips from left to right:
   - Format, for example "FLAC 16-bit 44.1 kHz" or "MP3 320 kbps". A transcoded stream shows the delivered format
     and a note, for example "Opus 128 kbps (transcoded)", in the colour `tertiary-container`.
   - Queue position, for example "4 of 12", with a queue icon. A tap opens the queue (the expanded panel, see below).
   - Output device, for example "Pixel Buds Pro". A tap opens the output picker of the system.
   - Playback speed, for example "1.0x". A tap opens a list of speeds (0.5x up to 2.0x).
   - Sleep timer, for example "Sleep off". A tap opens a list: "Sleep off", 15, 30, 45, 60, and 90 minutes, "End of song", "End of album", and "End of queue".
   - The chips of the play modes that are on (section 7.10.1). They come after the sleep timer chip.
   A chip that has no data (for example the format of an unknown song) does not show.

There is no "next song" row. There is no rating row on the face of the player.

The top bar has a lyrics button (icon of three lines) between the album name and the overflow button. See section 7.8.1.

Expanded state:

![Expanded player](images/player-expanded-queue.png)

- A swipe up on the panel (or a tap on the queue position chip) expands the panel. The cover shrinks to 104 dp,
  and the title, the links, and the heart move to its right. The panel shows a drag handle at the top.
- The panel keeps the progress, the cluster, and the chip row. Under them it shows the full queue list.
  The current song has the colour `primary-container`. A tap on a song plays it.
  The user edits the order of the queue in the Queue screen.
- A swipe down on the panel returns to the normal state. A swipe down on the cover zone closes the player.

Wallpaper colours:

![Player with wallpaper colours](images/player-light-wallpaper.png)

Dark mode:

![Player in dark mode](images/dark/player.png)

### 7.8.1 Lyrics

The lyrics replace the cover in the full-screen player. The top bar, the panel with the progress line, and the five-button cluster stay as they are.

Entry:

- The lyrics button is in the top bar, 48 dp wide, left of the overflow button. It has the icon of three lines.
  Its description is "Show lyrics". While the lyrics show, the icon has the colour `primary` and the description is "Show the cover".
- A tap on the button switches between the cover and the lyrics. The choice stays from song to song and while the player is open.
  The lyrics view ends when the user closes the player layer and opens it again.
- While the queue is expanded, a tap on the button collapses the panel and shows the lyrics.

Lyrics view:

- It fills the cover zone: a rounded container (20 dp corner radius, colour `surface-container-low`), 20 dp margin at the left and at the right,
  8 dp above and below. A line has 20 dp padding at the sides and 12 dp above and below. The text role is `title-large`.
- Synced lyrics (each line has a start time): the current line has the colour `primary`. All other lines have `on-surface-variant`.
  The colour changes with the effects spring. The view scrolls by itself and keeps the current line at one third of its height.
  The current line is the last line that starts at or before the position (the same rule as the desktop app).
- A tap on a line of synced lyrics seeks to the start of that line, and the view follows again. Each line is a button of 48 dp height at least.
  A line with no text is a break of 24 dp. It is no button.
- A scroll by hand ends the automatic scroll. Then the button "Follow" shows at the lower right (16 dp from the edges). A tap on it
  scrolls to the current line and starts the automatic scroll again. The button does not show while the lyrics are not synced.
- Plain lyrics (no start times): the lines have the colour `on-surface-variant`. No line is current, no line is a button, and the view scrolls by hand only.
- The view shows the lines only. Word timing of the server is not used.

States with no lyrics:

- Loading: the loading indicator, in the middle of the container.
- No lyrics: the text "No lyrics".
- The lookup failed (no answer from the server, or the app is offline and the song is not on the device): the text "The lyrics did not load."
  and the button "Try again". The core does not keep a failed lookup, so the button asks again.

Where the lyrics come from: the core asks, in this order, the files of the downloads (a pinned song keeps its lyrics), the server, and
lrclib.net only when the user switched on "Look up on lrclib.net" (section 7.11). The app has no other source.

Accessibility: each line of synced lyrics is a button with the action "Go to this line". The current line has the state "selected".
No live region reads the lines out: TalkBack would then read each line while the song plays.

### 7.9 Audio behaviour that the screens show

- The player continues when the screen is off and after the user swipes the app away from the recent apps
  (see ANDROID_ARCHITECTURE.md, section 6.2). The user stops playback with the media notification or with the list of active apps.
- The next song starts without a gap when the format allows it (gapless).

### 7.10 Overflow sheet of the player

![Overflow sheet](images/player-overflow-sheet.png)

A bottom sheet opens from the overflow button. Rows from top to bottom:

- Song name and artist (a header line).
- Favourite (a heart, on or off).
- Rating: five stars. A tap on a star sets the rating. A tap on the active star clears it. Rating appears only here.
- Shuffle (a switch).
- Repeat (value: Off, All, One. A tap changes the value).
- Shuffle style, Repeat count, Stop after song, and Add similar at end (section 7.10.1).
- Play similar (section 7.10.1).
- Add to playlist (opens the playlist picker).
- Available offline (a switch).
- Go to album.
- Go to artist.

The rows are more than a small screen shows, so the content of the sheet scrolls.

### 7.10.1 Play modes

The core has the logic of each mode (the desktop app uses the same). The app only sets the mode and shows the state that the core sends.

| Control | Label | Values | Core command | Kept after a restart |
|---|---|---|---|---|
| Shuffle style | "Shuffle style" | "Random songs", "Random albums", "Weighted" | `SetShuffleStyle` | yes |
| Repeat count | "Repeat count" | "1 time", "2 times", "3 times", "5 times", "10 times" | `SetRepeatCount` | yes |
| Stop after song | "Stop after song" | switch | `SetStopAfterCurrent` | no |
| Add similar songs at the end of the queue | "Add similar at end" | switch | `SetAutoContinue` | yes |
| Play similar | "Play similar" | action | `PlaySimilar` | not a mode |
| Pitch correction | "Pitch correction" | switch | `SetPitchCorrection` | yes |

The rules, as the core applies them:

- Shuffle style "Random songs": every song has the same chance. "Random albums": the albums come in random order and the songs of an album keep the album order.
  "Weighted": a song with a higher rating, and a song that played less, comes earlier on average. A new style changes the play order at once while the shuffle is on.
- Repeat count counts the repeats of the repeat mode "One". With the count 2, the song plays 3 times. Then the repeat mode goes to "Off" and the queue goes on.
  The count has no effect in the other repeat modes.
- Stop after song: the playback stops when the current song ends. The core clears the flag when the playback stops. The sleep timer mode "End of song" uses the same flag,
  so the switch is on while that timer waits. A change of the switch changes the flag, and the sleep timer chip stays as it is.
- Add similar at end: when the last song of the queue ends, the core asks the server for songs that are like the artist of the last song. When the server has none, it takes random songs.
  The core adds the songs that are not in the queue yet, and the playback goes on. In offline mode, the queue ends as usual.
- Play similar: the core replaces the queue with the song and up to 50 songs that the server gives, and plays the first. The queue stays as it is when the server has no similar song
  (message "No similar songs"), when the server refuses (message "Similar songs did not load."), and in offline mode (message "Not available in offline mode").
- Pitch correction: on, the pitch stays the same when the speed changes. Off, the pitch follows the speed. The default is on.

Where each control lives:

- The overflow sheet of the player has all of them except Pitch correction, in the order of the table. Shuffle and Repeat stay above them.
  "Shuffle style" is dimmed while the shuffle is off, and "Repeat count" is dimmed while the repeat mode is not "One". A dimmed row still works.
- The Queue screen has the button "Modes". It opens a bottom sheet with the title "Play modes" and the same rows (Shuffle, Repeat, and the rows above, except Play similar).
- The menu of a song (the three dots of a row) has "Play similar" for that song.
- Settings, Playback has the group "Play modes" with Shuffle style, Repeat count, Add similar at end, and Pitch correction. These four are the values that the app keeps and sends to the core at each start.
  Both places write the same setting, so they show the same value.

State display:

- The core is the source of the state. The rows and the chips read the state of the player, not the setting.
- The player and the Queue screen show a chip for each mode that is on, in this order:
  "Stop after song" (icon stop), "Add similar at end" (icon of sparkles), "Repeat 3x" (shown while the repeat mode is "One"), and "Albums shuffle" or "Weighted shuffle"
  (shown while the shuffle is on and the style is not "Random songs").
  A tap on the chip of a switch turns it off. A tap on the chip of the repeat count or of the shuffle style opens a menu of the choices.
- The repeat key of the cluster keeps its icon and its colour. Its state text adds the count while the mode is "One": "One, 3 times".
- A mode that is off shows no chip and no permanent text.

Numbers: rows of the sheet are 56 dp high with a 24 dp icon, a gap of 24 dp, and a side padding of 24 dp (the rows of section 7.10). The chips are 32 dp high with a gap of 8 dp (section 4).
The value of a row (for example "Random albums") is body large in `on-surface-variant`. A dimmed row has the alpha of the other dimmed rows (`DIMMED_ALPHA`).
The button "Modes" has the shape and the height of the buttons "Shuffle" and "Save". The sheet has the shape of the overflow sheet (44 dp top corners).

Accessibility: a switch row has the role Switch and the state "on" or "off". A row with a value says its label and its value, for example "Shuffle style, Random albums".
Each row and each chip has a touch area of 48 dp at least. A chip says its text. The messages of Play similar go to the live region of the message bar.

### 7.11 Settings

![Settings](images/settings-root.png)

The root list has these cards, in this order: Appearance, Now playing, Bottom bar, Home grid, Playback, Data and storage,
Server. After a gap: About. Each card has a round icon, a title, and one line of text. A back arrow is at the top left.

Appearance:

![Appearance](images/settings-appearance.png)

- Mode: a button group (System, Light, Dark).
- Colour source: Wallpaper, Seed colour (with six preset swatches and one custom colour swatch), Album art.
  The selected source has the colour `primary-container`. The selected swatch shows a check mark.
- Preview: a strip of six colours (primary, primary container, secondary container, tertiary container, two surface containers).
- Pure black background: a switch. It works in dark mode only (see section 7.12 for the colours).

Bottom bar:

![Bottom bar](images/settings-bottom-bar.png)

- A list of the tabs (Home, Library, Search, Queue, Playlists, Favourites, Settings). Each row has a drag handle, an icon, a name,
  and a switch. The user drags to set the order. The switches set which tabs show in the bar (2 to 4).
  The hidden tabs go to the More menu in the same order.
- Mini player: the switch "Progress fill".

Home grid:

![Home grid](images/settings-home-grid.png)

- Columns: a button group (2, 3, 4).
- Tiles: the 8 tiles. Each row has a drag handle, an icon, a name, and a switch. The user drags to set the order.
- Sections: Recently played, Frequently played, Random albums. Each row has a drag handle and a switch.
- Every change shows on the Home screen at once.

Now playing (not drawn): switches for the chips of the player (format, output device, speed, sleep timer).
The queue position chip cannot be turned off.

Playback (not drawn): two groups, "Wi-Fi" and "Mobile data". Each group has two rows with the chosen value at the end of the row:
the maximum streaming bit rate (Original, 320, 256, 192, 128, 96 kbps) and the transcode format (Server default, MP3, Opus).
A tap on a row opens a menu of the choices. The default of both groups is Original and Server default.
The app uses the group of the network that is active now and changes to the other group when the network changes, also during playback.
The song that plays goes on. The next stream request uses the new group.
The rule: "Mobile data" applies to a network that is metered (it lacks the capability `NET_CAPABILITY_NOT_METERED`).
This includes mobile data, roaming, and a Wi-Fi network that the user marked as metered. "Wi-Fi" applies to all other networks (Wi-Fi, Ethernet).
The chip of the format in the player (section 7.8) shows the bit rate of the stream that plays: the rate that the player reports,
else the limit of the stream, else the default rate of the format. It shows no number when none is known.

ReplayGain and lyrics (in the page Playback, below the two groups of the quality):

- The group "ReplayGain": the row "Mode" with the value Off, Track, Album, or "Album in order, else track" (a tap opens a menu),
  the slider "Preamp" (−15 dB up to +15 dB, steps of 0.5 dB, the gain at the end of the label), the slider "Songs without data" (the same range),
  and the switch "Prevent clipping". The three controls below the row "Mode" are dimmed and do not work while the mode is "Off".
  The default is the mode "Off", preamp 0 dB, songs without data 0 dB, and "Prevent clipping" on.
- The group "Lyrics": the switch "Look up on lrclib.net" (off by default). It lets the core send the artist, the title, the album, and the length
  of a song to lrclib.net when the server has no lyrics for it.
- The rules of the gain are the rules of the desktop app and live in the core: "Track" uses the track gain. "Album" uses the album gain, or the
  track gain when the song has no album gain. "Album in order, else track" uses the album gain when the queue plays the album of the song in order.
  The preamp is added to the gain of a song that has values. A song without values gets the gain of "Songs without data".
  "Prevent clipping" lowers the gain so that the peak of the song stays at full scale at most. The core limits the gain to −96 dB up to +12 dB.

Play modes (in the page Playback, below the group "Lyrics"): the rows "Shuffle style" and "Repeat count" with the value at the end of the row (a tap opens a menu of the choices),
and the switches "Add similar at end" and "Pitch correction". The defaults are "Random songs", "1 time", off, and on. The rules are in section 7.10.1.

Data and storage (not drawn): cache size limit, the size that the cache uses now, and a button "Clear cache".

Server (not drawn): the server address, the user name, the confirmation of plain HTTP for this address (with a button to remove it),
and a button "Sign out". Sign out removes the password from the secret store.

About (not drawn): version, licence (GPL-3.0-or-later), and the licences of the libraries.

### 7.12 Dark mode

Dark mode has the same layout as light mode. Only the colour roles change.

- Container surfaces in the mockup (HSL lightness): standard dark: surface 7, `surface-container-low` 10, `surface-container` 13,
  `surface-container-high` 17, `surface-container-highest` 22.
  Pure black option: surface black, and the containers 5, 9, 13, and 18. The containers stay lighter than the surface,
  so tiles, chips, and the pill stay visible.
- The heart is filled in the colour `primary` when the song is a favourite. It is an outline in `on-surface-variant` when it is not.
- The border of an outlined chip (for example the search filters) uses the colour `outline`, not `outline-variant`.
- Every pair in the table below passes (text 4.5:1, shapes and icons 3:1). Test the pairs again for every colour scheme that the app builds.

Contrast ratios in dark mode (WCAG, computed for the tones of the mockup):

| Pair | Seed | Seed, pure black | Wallpaper | Wallpaper, pure black | Album art | Album art, pure black |
|---|---|---|---|---|---|---|
| Body text on surface | 14.81 | 16.43 | 15.07 | 17.01 | 14.93 | 16.68 |
| Secondary text on surface | 9.86 | 10.94 | 10.53 | 11.89 | 10.15 | 11.34 |
| Chip text on chip (`surface-container-highest`) | 9.53 | 10.96 | 9.17 | 10.73 | 9.37 | 10.87 |
| Active tab label on indicator, selected chip text | 7.70 | 7.70 | 6.37 | 6.37 | 7.11 | 7.11 |
| Play key icon on key (`on-primary` on `primary`) | 7.43 | 7.43 | 7.01 | 7.01 | 7.60 | 7.60 |
| Pill text on track | 11.37 | 12.84 | 11.11 | 12.78 | 11.26 | 12.82 |
| Pill text on fill | 6.80 | 7.62 | 5.56 | 6.30 | 6.20 | 6.99 |
| Link text on panel (`primary` on `surface-container-high`) | 6.89 | 7.77 | 10.55 | 12.14 | 8.48 | 9.65 |
| Current row text (`on-primary-container` on `primary-container`) | 8.07 | 8.07 | 5.28 | 5.28 | 6.78 | 6.78 |
| Tile text on tile | 12.84 | 14.19 | 12.78 | 14.38 | 12.82 | 14.28 |
| Warning card text | 8.23 | 8.23 | 8.23 | 8.23 | 8.23 | 8.23 |
| Play key and heart (`primary`) on pill fill, shape rule 3:1 | 4.12 | 4.61 | 5.28 | 5.98 | 4.67 | 5.26 |
| Chip border (`outline`) on surface, shape rule 3:1 | 5.32 | 5.90 | 5.83 | 6.59 | 5.54 | 6.19 |

Dark images (all screens are in `images/dark/`, with the same names as the light images):

![Home dark](images/dark/home.png) ![Player dark](images/dark/player.png) ![Queue dark](images/dark/queue.png)

Other colour sources and pure black (`home-wallpaper`, `player-wallpaper`, `home-album-art`, `player-album-art`, `home-pure-black`,
`player-pure-black` in `images/dark/`):

![Player dark, wallpaper](images/dark/player-wallpaper.png) ![Player dark, album art](images/dark/player-album-art.png) ![Home dark, pure black](images/dark/home-pure-black.png)

### 7.13 Messages

- A short message (a Material snackbar, shown above the bottom bar and the pill) tells the user that something did not work, or that an action did what it should.
  A new message replaces the one on the screen. The message has no button.
- The core sends the kind of the message and the reason, never a text. The app has the texts. A message says what did not work and, when the reason is known, why
  ("Cannot save the favourite. The server cannot be reached.", "The server did not accept the change to the playlist.").
- The messages in version 1: a playlist write that failed, a favourite or a rating that the server did not store, "Added 1 song to Road trip" after "Add to playlist",
  and the notices of the queue (songs that cannot play, an action that needs the server).
- The core has more updates that say that a write failed (bookmarks, radio stations, downloads, groups). Version 1 has no screen that can cause them,
  so the app shows no message for them. The code that turns an update into a message (`notices.rs`) lists the others, so a new feature adds its message there.

## 8. Shapes and motion

- Use the Material 3 Expressive shapes and motion scheme. The cover of the player is a plain rounded square.
  Do not use unusual shapes for covers.
- Playback progress in the full-screen player uses the wavy progress indicator. The shape of the pill keys follows the Material shape scheme.
- Loading states use the Material loading indicator. A refresh uses the pull-to-refresh indicator.
- Respect the system setting that removes animations.

## 9. Type

Use the Material 3 type roles and the font Roboto Flex (the system font has the same family on Pixel devices).

| Use | Role |
|---|---|
| Screen title (Home, Library) | `headlineMedium`, regular weight |
| Player title | `headlineMedium`, bold, width axis 112 |
| Section title | `titleLarge` |
| List title | `bodyLarge` |
| Second line, meta line | `bodyMedium`, colour `on-surface-variant` |
| Chip text, labels | `labelMedium` |

## 10. Check list

Compare each screen with the image of the same name in `images/`. The order of the elements, the number of keys,
and the position of the heart shall match. Pixel values can differ with the density of the phone.

The result of this check for milestone A8 is in [A8_CHECKLIST.md](A8_CHECKLIST.md).
