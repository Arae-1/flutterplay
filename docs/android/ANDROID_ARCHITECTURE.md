<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay for Android: architecture and technical decisions

This document gives the technical decisions for the Android app.
The product and UX design is in [ANDROID_DESIGN.md](ANDROID_DESIGN.md).
The plan for the Rust core is in `RUST_PLAN.md` (sections 4.2, 4.3, 8, 9, and 11) at the root of the repository.
The state of the project is in `STATE.md`. Read both files before you start.

Date of all version checks in this document: 2026-11-25.

## 1. Decisions in short

| Topic | Decision |
|---|---|
| UI | Jetpack Compose with Material 3 Expressive (Compose Material3 1.5.0) |
| Core | The Rust core of the repository, used through UniFFI (Kotlin bindings, library mode) |
| Audio | Media3 ExoPlayer, behind the `AudioPlayer` trait of `flutterplay-platform` |
| Background playback | A `MediaSessionService` with the foreground service type `mediaPlayback` |
| Secrets | Android Keystore, behind the `SecretStore` trait |
| Plain HTTP | Allowed for any host in the network security config. The app enforces the per-URL confirmation itself |
| ABIs | `arm64-v8a` (release and debug), `x86_64` (emulator) |
| Application ID | `local.arae.flutterplay` |
| SDK | `minSdk` 36, `compileSdk` 37, `targetSdk` 37 |
| Rust to Android build | `cargo-ndk`, called from a Gradle task |
| Build place | Only the remote builder. Never on the laptop |
| Google services | None. The app works on GrapheneOS without Google Play services |
| Distribution | Sideload only (`adb install`) |

## 2. Verified versions

Sources are official. "Metadata" means the file `maven-metadata.xml` of the repository.

| Item | Version used | Newer or other versions seen | Source |
|---|---|---|---|
| Android Gradle Plugin (AGP) | 9.5.2 | 9.6.0-alpha06 | Google Maven metadata (`com/android/tools/build/gradle`). Release notes: developer.android.com/build/releases/agp-9-5-0-release-notes |
| Gradle | 9.9.2 | none | services.gradle.org/versions/current |
| Kotlin | 2.4.21 | 2.5.0-RC2 | Maven Central metadata of `kotlin-gradle-plugin` |
| Compose BOM | 2026.11.01 | none | Google Maven metadata. The BOM pom maps `material3` to 1.5.0 and `ui`, `foundation`, and `runtime` to 1.13.0 |
| Compose Material3 | 1.5.0 (2026-11-18) | 1.6.0-alpha01 | developer.android.com/jetpack/androidx/releases/compose-material3 |
| Media3 (`exoplayer`, `session`, `datasource-okhttp`) | 1.11.1 | 1.12.0-rc01 (2026-11-25) | Google Maven metadata |
| UniFFI | 0.32.2 | none | crates.io |
| JNA (needed by the UniFFI bindings) | 5.19.1 (`@aar`) | none | Maven Central metadata |
| cargo-ndk | 4.1.2 | none | crates.io |
| rust-android-gradle (not used) | v0.11.0 (2026-11-16) | none | GitHub release |
| Rust | 1.100.0 | none | `rust/rust-toolchain.toml` and RUST_PLAN.md section 2.1 |
| Android NDK | r30, `30.0.16248370` | none | The newest `ndk;30.*` package in the SDK repository (`repository2-3.xml`). This version is installed in `~/Android/Sdk/ndk/` |
| SDK platform | `android-37.2` (API 37) | none | SDK repository and `~/Android/Sdk/platforms/` |
| Build tools | 37.0.0 | none | `~/Android/Sdk/build-tools/` (AGP 9.5 needs 36.0.0 or newer) |
| Coil (image loading) | 3.6.3 (`coil-compose`, `coil-network-okhttp`), used from A4 | none | Maven Central metadata. Sources of 3.6.3 read for `OkHttpNetworkFetcherFactory`, `ImageRequest` cache keys, `DiskCache`, `SingletonImageLoader.Factory` |
| kotlinx.coroutines (`android`, and `guava` from A6, for `future {}` in the cover loader of the session) | 1.11.0 | none | Maven Central metadata (`kotlinx-coroutines-guava` 1.11.0 is the newest) |
| `activity-compose` | 1.13.0 | 1.14.0-alpha03 | Google Maven metadata |
| `lifecycle-runtime-compose` | 2.11.1 | none | Google Maven metadata |
| DataStore (preferences) | 1.3.0 | none | Google Maven metadata |
| Navigation 3 (`navigation3-runtime`, `navigation3-ui`) | 1.2.2 | 1.3.0-alpha05 | Google Maven metadata (2026-11-26). Sources of 1.2.2 read for `NavDisplay`, `entryProvider`, `rememberNavBackStack` |
| kotlinx.serialization (core) and its Gradle plugin | 1.13.0, plugin 2.4.21 (the Kotlin version) | plugin 2.5.0-RC2 | Maven Central metadata. The back stack keys need `@Serializable` |
| JUnit, `androidx.test` runner, `androidx.test.ext` JUnit | 4.13.2, 1.7.0, 1.3.0 | 1.8.0-alpha04 and 1.4.0-alpha04 | Maven Central and Google Maven metadata |
| OkHttp (`okhttp`, `mockwebserver3` for tests) | 5.5.1 (2026-10-22) | none | Maven Central metadata. The changelog (github.com/lysine-dev/okhttp, the new home of square/okhttp) lists a security fix for compromised intermediate certificates. `media3-datasource-okhttp` 1.11.1 and `coil-network-okhttp` 3.6.3 ask for 4.12.0. Gradle uses 5.5.1 for all of them. Re-check this at A4 and A5 |
| `lifecycle-viewmodel-compose`, `lifecycle-runtime-compose`, `lifecycle-viewmodel-navigation3` | 2.11.1 | 2.12.0-alpha06 | Google Maven metadata (2.11.1 exists for `lifecycle-viewmodel-navigation3`). Sources read for `rememberViewModelStoreNavEntryDecorator`. Used from A4 |
| `kotlinx-coroutines-test`, Compose `ui-test-junit4` and `ui-test-manifest` (test only) | 1.11.0, BOM 2026.11.01 | none | Maven Central metadata and the BOM. Added at A4 |
| `rustls-platform-verifier` (Rust) and `rustls-platform-verifier-android` (Rust and Kotlin part) | 0.7.1 and 0.2.0 | none | `Cargo.lock`. The Maven archive of the Kotlin part (`org.rustls:rustls-platform-verifier:0.2.0`) is at github.com/rustls/rustls-platform-verifier (branch `maven-archive`). The README names the group `rustls` in one place and `org.rustls` in another. The Maven metadata and the POM say `org.rustls` |
| `jni` (Rust) | 0.22.4 | none | `Cargo.lock`. The verifier crate uses this version |
| `adb` on the laptop | 37.0.0p1 | none | `adb server-status` |
| JDK | 17 or newer | none | AGP 9.5 needs 17. Gradle 9.9.2 runs on 17 up to 27 (docs.gradle.org compatibility table) |

Notes on the table:

- AGP 9.5 needs Gradle 9.6.0 or newer, JDK 17 or newer, and supports API 37 as the highest level.
- The table of docs.gradle.org lists Kotlin 2.4.21 as the Kotlin version embedded in Gradle 9.9.
- AGP 9 has built-in Kotlin. Do not apply the plugin `org.jetbrains.kotlin.android`.
  AGP 9.0 depends on the Kotlin Gradle plugin 2.2.10 at run time. To use Kotlin 2.4.21, add
  `classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.4.21")` in the `buildscript` block of the top-level build file
  (source: AGP 9.0 release notes, section "Upgrade to a higher KGP version").
- The Compose compiler is a Gradle plugin: `org.jetbrains.kotlin.plugin.compose`, with the same version as Kotlin (2.4.21).
- Media3 1.12.0-rc01 exists. Use the stable 1.11.1 until 1.12.0 is stable.
- Use the ranges of the BOM. Add `androidx.compose.material3:material3` without a version (the BOM gives 1.5.0).
- `compileSdk` uses `release(37) { minorApiLevel = 2 }` because only `android-37.2` is installed.
- The icon set (decided at milestone A2): vector drawables of Material Symbols (Rounded, weight 400, filled, 24 dp) in
  `android/app/src/main/res/drawable/`, one file for each icon. Source: github.com/google/material-design-icons (Apache-2.0),
  path `symbols/android/<name>/materialsymbolsrounded/<name>_fill1_24px.xml`. The files name the commit. Add each new icon the same way.
  Reason: the debug APK with `material-icons-extended` 1.7.8 (in the BOM) was 66.4 MB, and 60 MB of it was code of the icons.
  The same app with 14 vector files was 34.7 MB. Version 1 has no minification, so the library would stay whole.

## 3. Compose component names (verified)

How the names were verified: the author downloaded `material3-android-1.5.0-sources.jar` and `material3-android-1.6.0-alpha01-sources.jar`
from `dl.google.com/dl/android/maven2/androidx/compose/material3/material3-android/` and read the public function names.
The author also read the raw text of the release notes page. The sources are the reference. The release notes contain two errors
(they name `SplitButton` and `WavyLinearProgressIndicator`, which do not exist in the sources).

| Need in the design | Name in Compose Material3 1.5.0 | Notes |
|---|---|---|
| Wavy progress (full-screen player only) | `LinearWavyProgressIndicator` | In the sources of 1.5.0 and 1.6.0-alpha01. The circular form is `CircularWavyProgressIndicator`. Defaults object: `WavyProgressIndicatorDefaults` |
| Split button (Play with a menu) | `SplitButtonLayout` | The function `SplitButton` does not exist in 1.5.0 and in 1.6.0-alpha01. Use `SplitButtonLayout` with `SplitButtonDefaults` |
| Button group (Shuffle and Save, Mode) | `ButtonGroup` | In 1.5.0. The release notes say it is stable |
| Toggle buttons | `ToggleButton` and `FilledTonalToggleButton` | In 1.5.0 |
| Bottom bar | `ShortNavigationBar` and `ShortNavigationBarItem` (not used) | Checked at A2 in the 1.5.0 sources: the bar sets `defaultMinSize(minHeight = 64.dp)` (a token) and has no height parameter. Both measure policies give all items the same width, so the active tab cannot be wider than the others. The design needs a 56 dp bar and a wide active tab. The app uses a custom bar (`BottomBar.kt`) that follows the item style: indicator colour `secondaryContainer`, indicator height 40 dp, active slot 3 times as wide as the others |
| Floating toolbar | `HorizontalFloatingToolbar` and `VerticalFloatingToolbar` | There is no function with the name `FloatingToolbar`. The design needs no floating toolbar |
| Expressive theme | `MaterialExpressiveTheme` | In `MaterialTheme.kt`. Also `expressiveLightColorScheme` |
| Dynamic (wallpaper) colours | `dynamicLightColorScheme` and `dynamicDarkColorScheme` | Platform feature. It works on AOSP based systems |
| Shapes | `MaterialShapes` (Cookie9Sided, Clover4Leaf, Pill, Arch, Square and others) | The player cover uses a plain rounded rectangle, not these shapes |
| Loading | `LoadingIndicator`, `ContainedLoadingIndicator` | Experimental in 1.5.0 (release notes). Opt in with `@OptIn(ExperimentalMaterial3ExpressiveApi::class)` |
| Bottom sheet (overflow sheet) | `ModalBottomSheet` | In 1.5.0 |

The source file read for each name: `WavyProgressIndicator.kt`, `SplitButton.kt`, `ButtonGroup.kt`, `ShortNavigationBar.kt`,
`FloatingToolbar.kt`, `MaterialShapes.kt`, `MaterialTheme.kt`.
The annotation `ExperimentalMaterial3ExpressiveApi` does not appear on the wavy progress, split button layout, short navigation bar,
floating toolbar, and button group functions of 1.5.0.
Re-check the names after any update of Material3 (a new version can add `SplitButton`).

## 4. Project layout

```
android/                      Gradle project (outside the Cargo workspace, see RUST_PLAN.md section 4.1)
  settings.gradle.kts
  build.gradle.kts            top level (KGP classpath, plugin versions)
  gradle/libs.versions.toml   version catalog
  app/                        the application module (package local.arae.flutterplay)
rust/crates/flutterplay-android  the UniFFI crate (cdylib). RUST_PLAN.md names it.
rust/crates/uniffi-bindgen    a small crate that runs the UniFFI bindgen (needed by UniFFI 0.32, see section 5.3)
```

- The Rust workspace stays where it is. The crate `flutterplay-android` is a member of the workspace.
  It depends on `flutterplay_core` and on the platform crate `flutterplay_platform` (traits).
  No other core crate depends on UniFFI (RUST_PLAN.md section 4.1, rule 1).
- The file `rust/rust-toolchain.toml` pins Rust 1.100.0. Add the targets `aarch64-linux-android` and `x86_64-linux-android`.
- `flutterplay_theme` has the cargo feature `cxx` (on by default). It holds the cxx bridge for the desktop app.
  The types (`Hct`, `ColorSet`, `Scheme`, `Palette`, `QtPalette`) are plain Rust types in `types.rs`. The bridge (`bridge.rs`) holds copies
  of them and converts with `From`. The bridge functions only convert and call the plain functions. `build.rs` runs `CxxQtBuilder` only with the feature.
  `cxx`, `cxx-qt-build`, and `flutterplay_cxx_unify` are optional dependencies of the feature.
  `flutterplay_android` depends on the crate with `default-features = false`, so the Android build has no Qt and no cxx.
  `tools/mobile/check-core-boundary.sh` checks the dependency tree of this case.
- The module `material.rs` of `flutterplay_theme` gives the Material 3 colour roles: `material_from_source(seed)` and
  `material_from_image(rgba, width, height)`. Both return a `MaterialPalette` (the light and the dark `MaterialScheme`).
  The functions use `hct.rs` and `with_contrast`. They move the tone of `primary` and `error` until they reach 4.5:1 on every surface and on their `on` colour
  (this fixes `primary` at run time, ANDROID_DESIGN.md, section 6). For the containers, `secondary`, and `tertiary`, the `on` colour moves.
  Every text pair reaches 4.5:1.
  A grey seed or an image with no clear colour gives a neutral scheme.
  `flutterplay_android` exports them through UniFFI (`material_palette_from_seed`, `material_palette_from_image`; the types are remote records).
  Kotlin has the package `local.arae.flutterplay.core`. The Rust tests of the contrast rule run for many seeds (`tests/material.rs`).
- The crate `flutterplay_android` (milestone A3) has these modules: `handle.rs` (`CoreHandle`, the `UpdateListener` trait, `AppPaths`),
  `session.rs` (the view of the session, the sign-in problem kinds), `secrets.rs` (the foreign `ForeignSecretStore` trait and the adapter to
  the `SecretStore` trait), `player.rs` (`SilentPlayer`, the player of the core until A5), `library.rs` (A4: the rows, the pages, the filters, and the sort tables), `theme.rs`, and `tls.rs`
  (only for Android: the start of the TLS verifier, section 7.4).
- Do not copy the Rust logic to Kotlin. The UI holds only presentation state.

## 5. Rust core through UniFFI

### 5.1 The boundary

Follow RUST_PLAN.md section 4.2. Short form:

- Commands go in. State comes out as `Update` values. Lists go as diffs (`ListDiff`).
  The library queries are `suspend fun` in Kotlin (UniFFI turns an async Rust function into a Kotlin `suspend fun`).
- The core owns a tokio runtime. UniFFI calls can come from any Kotlin thread. The `Core` handle is `Send + Sync`.
- The updates go out through a foreign trait: `#[uniffi::export(with_foreign)] trait UpdateListener`.
  Kotlin wraps it in a `StateFlow` (state) and a `SharedFlow` (events).
- The `Core` is a process singleton. The `Application` class owns it. The `MainActivity` and the `PlaybackService` use the same object.
- Decided at A3: the boundary is narrow. The crate does not export `Command` and `Update` as they are (`Update` holds dozens of types of
  many crates). It exports the object `CoreHandle` with one method for each action of the UI (`sign_in`, `cancel_plain_http`,
  `sign_in_again`, `forget_server`), and the enum `CoreUpdate` with only the updates that the screens use. The first case is
  `Session` (a `SessionView`: phase, server, user, plain HTTP flag, and a `Problem` with a flat `ProblemKind`).
  Each milestone adds the cases that its screens need. This differs from the sketch in RUST_PLAN.md section 4.2.
  The thread `flutterplay-updates` reads the `UpdateStream` and calls `UpdateListener.on_update`. It sends a session view only when the view changes.
- Decided at A4: the library queries are `suspend fun` methods of `CoreHandle`. They read the library cache of the core (SQLite), not the server.
  The rows are slim records (`AlbumRow`, `ArtistRow`, `SongRow`, `GenreRow`, `PlaylistRow`) with the id of the cover and the letter of the section
  (`section`, from the sort key of the core, so Kotlin has no sort rules). A list is a range: `albums(filter, offset, limit)` gives an `AlbumPage`
  (`rows` and `total`). `ListFilter` has the sort order, `album_id`, `artist_id`, `genre`, `playlist_id`, `starred_only`, and a text.
  The methods are `albums`, `artists`, `songs`, `genres`, `playlists`, `album`, `artist`, `playlist`, `home_albums`, `refresh_home_albums`, and `search`.
  `sort_choices` and `default_sort_order` give the sort fields of a list. `cover_url(id, size)` gives the address of a cover (see section 8).
  `CoreUpdate` has a second case, `LibraryChanged { revision }`, and `SessionView` has `syncing`. A list reads its rows again at each revision.
  The core got three thin queries for this (`Core::album`, `Core::playlist`, `Core::cover_url`) and the store got `album_by_id`.
  A test polls the queries on an executor that is not tokio (`library_queries.rs`), as Kotlin does.
  The lists are pages, not diffs (RUST_PLAN.md section 4.2): a library list is pulled. Kotlin keeps the pages in `PagedList` (100 rows a page, random access: see section 9.3).
  Paging 3 is not used: the core gives the total and a stable order, so a small own class is enough and adds no library.
- Decided at the fast scroller: `CoreHandle.sections(kind, filter)` gives the section index of a list: the letter and the offset of the first row of each section, in the order of the list
  (see section 9.3). The call is empty when the list is not sorted by name.
- Decided at the playlist milestone: `CoreHandle` has the playlist writes `playlist_rename`, `playlist_delete`, `playlist_remove_at`, `playlist_move`, and `playlist_set_public` (the core commands
  `PlaylistRename`, `PlaylistDelete`, `PlaylistRemoveAt`, `PlaylistMove`, `PlaylistSetPublic`). A write goes to the server first. The core then changes its cache and sends `LibraryChanged`,
  so a list reads its rows again. `PlaylistMove` is the exception: the core changes its cache first and sends the whole order to the server after that, so the UI moves the row in its loaded pages
  at once (`PagedList.move`). A playlist write that fails sends `PlaylistFailed` and changes nothing on the server (a failed move leaves the new order in the cache, as on the desktop).
  `PlaylistRow` has `is_public` and `owned`. The core decides `owned` (`Playlist::is_owned_by` of `flutterplay_types`: the owner is empty or the user name of the session),
  so Kotlin has no rule for it, and the desktop uses the same function. `ListFilter.own_playlists_only` selects the playlists of the user (the picker uses it). The handle gives the user name of
  the session to the conversion (`ListFilter::into_query`).
- Decided at the playlist milestone (messages): `CoreHandle::start` no longer drops the failure updates. The module `notices.rs` turns an `Update` into a `NoticeView` (`PlaylistFailed`, `FavouriteFailed`,
  `RatingFailed`, `SongsAdded`, `SongsSkipped`, `NoSongCanPlay`, `OfflineNotPossible`) with a `FailureReason` (`Unreachable` or `Refused`). The detail text of a core error is not sent: it can hold an address.
  The `match` over `NoticeCode` has no `_` arm, so a new code of the core needs a decision. The updates of features that the app has no command for (bookmarks, radio, pins, downloads, groups, similar songs)
  stay out. A feature that adds such a command adds its `NoticeView` there. `CoreUpdate::Notice` goes to `CoreSession.notices` (a `SharedFlow`, not the `updates` flow, which drops old events). The shell shows each message with
  `NoticeHost` (`ui/common/Notices.kt`: `SnackbarHost` of Material3 1.5.0; `showSnackbar` in `collectLatest`, so a new message replaces the old one). The texts are in `strings.xml`.
- Decided at A5: `CoreHandle` has the commands of the player and of the queue (`play_songs`, `play_list`, `shuffle_list`, `queue_list_next`, `queue_list_end`, `pause`, `resume`,
  `toggle_play_pause`, `next`, `previous`, `seek`, `set_shuffle`, `set_repeat`, `set_speed`, `start_sleep_timer`, `play_index`, `queue_play_next`, `queue_append`, `queue_remove`,
  `queue_move`, `queue_clear`, `set_favourite`, `set_rating`, `playlist_add_songs`, `playlist_create`, `playlist_create_from_queue`). `play_list` takes a `ListFilter`, reads the
  song ids in Rust (up to 5000 songs around the row), and sends `Command::Play`. So Kotlin never holds all ids of a list.
  `shuffle_list` takes a `ListFilter` too. It reads the first 5000 song ids and sends one command, `Command::PlayShuffled`. The core turns the shuffle mode on, replaces the queue,
  and plays a random row (`PlaybackController::play_songs_shuffled`). The core builds the play order after the shuffle mode is on, so the random song is the first song of the order.
  The detail screens of an album, an artist, and a playlist call it through `PlaybackActions.shuffleList`. The queue panel and the Queue screen read the same order from `UpNext`.
  `CoreUpdate` has the cases `Player` (a `PlayerView`, sent only when it changes), `Queue` (a `QueueChange`: the diffs of the core, applied in Kotlin), `UpNext` (the entry ids after the
  current song in play order), `SleepTimer`, and `Stream`. `CoreSession` keeps each of them in its own `StateFlow`. These updates do not go to the `updates` `SharedFlow`:
  the player sends 4 or more updates each second, and the buffer of 64 slots would drop the session events that the sign-in screen needs.
  `CoreHandle::start` takes the player (`ForeignAudioPlayer`, a foreign trait). The core gives the sink of its events to the player with `attach`. The sink (`PlayerEventSink`) is a
  Rust object that Kotlin calls: `PlayerEvents` is implemented in Rust, so it is not a foreign trait.
- Decided at offline O3 (section 12 of [OFFLINE_DESIGN.md](OFFLINE_DESIGN.md)): `CoreHandle` has the commands `pin`, `unpin`, `set_offline_settings`, `set_offline_mode`, `pause_downloads`, `resume_downloads`,
  `retry_failed_downloads`, and `redownload_all`, and the queries `pins`, `song_states`, `all_song_states` (added in O5: the icons of the rows read the state of all songs at once), `offline_free_bytes`, and `cover_offline_file`. `ListFilter.playable_only` selects the items that have a song on the device.
  `CoreUpdate` has the cases `Offline` (kind and probe flag) and `Downloads` (counts, bytes, active files, stop reason). `Downloads` has a `StateFlow` of its own (`CoreSession.downloads`): it comes up to 4 times each second,
  so it stays out of `updates`. `NoticeView` has `PinFailed { kind, id, reason }` and the three `Redownload*` cases. `SessionView.pending_writes` is the count of the writes that wait for the server.
  The module `offline.rs` holds the slim views. The core does not export `ConfirmFolder` and the move of the folder: the app sets the folder at each start. A sign out (`ForgetServer`) deletes the downloaded files of the profile.
  An async call of the core that needs tokio shall enter the runtime of the core (`Core::on_runtime`). The tests of the crate that read the handle poll the calls with `test_support::block_on` (no tokio on the thread), as Kotlin does.
- Decided at offline O4 (see OFFLINE_DESIGN.md, sections 9.2 and 9.3): `CoreHandle` has `set_download_network_allowed` and `set_download_limit`. `FlutterplayApplication.startOffline` sends the default folder (chosen), the network rule
  (`downloadNetworkAllowed(wifiOnly, metered)` from the setting and `NetworkMeter`), and the limit at each start and at each change. `CoreSession.pins` is the list of the pins. It reads again when the revision or the counts of the files change.
  The package `offline` has `OfflineJobService` (a user-initiated data transfer job: the notification with the progress of the run, "Pause", and "Resume"), `OfflineJobScheduler` (schedules the job while files wait and an activity is visible),
  `DownloadsNotification` (channel "downloads", low importance), and `DownloadsActionReceiver`. The rules of the job and of the pin states are pure functions in `data/OfflineRules.kt` (JVM tests). `PinToggle` is the toggle of the album and the playlist screens.
- Decided at offline O6 (see OFFLINE_DESIGN.md, sections 4.3 to 4.7 and 11): the package `ui/downloads` has the screen "Downloads" and the dialog "Download all again". `FlutterplayApplication` sends the download quality (`downloadQualityKey`) and the saved manual offline mode at each start, ends the automatic offline mode when `NetworkMeter.returned` fires, and owns `setWorkOffline`, `downloadNow`, and `downloadsRequested` (the notification opens the screen). `CoreSession.visible(filter)` adds `playable_only` in offline mode, and `reloadOnLibraryChange` reads the lists again when the mode changes. `OfflineBar` sits above the navigation in `FlutterplayApp` and consumes the status bar inset while it shows.
- Decided at the play modes milestone (ANDROID_DESIGN.md, section 7.10.1): `CoreHandle` has `set_shuffle_style`, `set_repeat_count`, `set_stop_after_current`, `set_auto_continue`, `set_pitch_correction`,
  and `play_similar(song_id)`. `play_similar` is async: it reads the song from the cache with `Core::song_details`, so the command has the seed song that the core needs (`Command::PlaySimilar { id, seed }`).
  `PlayerView` has `shuffle_style` (`ShuffleStyleView`), `repeat_count`, `stop_after_current`, `auto_continue`, and `pitch_correction`. The core keeps the values. The screens show them from the `PlayerView`.
  `NoticeView` has `NoSimilarSongs` and `SimilarFailed` (from `Update::SimilarSongsFailed`). The code `SimilarOffline` gives the existing `OfflineNotPossible`.
  The core clamps the repeat count to 1 up to 10. A test of the crate checks that each setter reaches the `PlayerView`.
- Kotlin: `CoreSession` implements `UpdateListener`. It holds the state in a `StateFlow` (`session`) and sends every update to a `SharedFlow` (`updates`).
  A screen that needs each change (the sign-in screen waits for the end of the connect attempt) collects `updates`, because a `StateFlow` can skip a short state.

### 5.2 Platform traits that version 1 implements in Kotlin

| Trait (RUST_PLAN.md 4.3) | Kotlin implementation |
|---|---|
| `AudioPlayer` and `PlayerEvents` | `ExoAudioPlayer`, on Media3 (section 6) |
| `SecretStore` | `KeystoreSecretStore` (section 7.3) |
| `Paths` | `Context.filesDir`, `Context.cacheDir` |
| `NetworkState` | `ConnectivityManager` callbacks |
| `MediaControls` | Not needed. The Media3 session gives the media notification and the media buttons |

State at A5: `SecretStore`, `Paths`, and `AudioPlayer` are done (`KeystoreSecretStore`, `AppPaths`, `ExoAudioPlayer`). The core runs with no second player,
no group platform, and the default HTTP transport (reqwest). `NetworkState` comes later.

Not implemented in version 1: `Discovery*` (no group playing), `Notifier`, `Tray`, `Shortcuts`.
The core must run with these traits absent. Check this at milestone A1.

The offline files need no Kotlin trait. The core makes its own downloader (`ReqwestDownloader`) and its own `OfflineManager` when the
transport starts. A test of the crate (`offline_tests.rs`, milestone O0 of [OFFLINE_DESIGN.md](OFFLINE_DESIGN.md)) pins an album on the fake server,
waits for the files in `data_dir/offline`, and checks that the core gives the path of a file to the player.
The tests of the crate share their helpers in `test_support.rs` (a listener that collects the updates, a player that does nothing or records the loads).

`PlayerCaps` for Android: `gapless = true`, `exact_position = false`, `equalizer = false`, `analysis = false`,
`replaygain = true` (since milestone R, section 6.4), `crossfade = false`. The sleep timer and the speed are core features. The speed goes to
`Player.setPlaybackParameters`.

### 5.3 Build of the Rust library

Decision: use `cargo-ndk` 4.1.2, called from a Gradle `Exec` task. Do not use `rust-android-gradle`.

Reasons:

- `cargo-ndk` is a small command. It builds for the ABIs that you name and writes the `.so` files in the `jniLibs` layout.
  The Gradle task is about 30 lines. It has no coupling to AGP internals.
- `rust-android-gradle` v0.11.0 needs AGP 9 and Gradle 9.1. It works with AGP 9.5.2, but it is a plugin that reads AGP variant
  objects and changes with AGP versions. A failure in the plugin blocks the whole build. The Exec task fails with a clear cargo error.
- The remote builder runs the same `cargo` commands as the tests (MOBILE_TESTING.md uses `cargo ndk` already).

Build steps (the Gradle task `buildRust` runs them from the `rust/` directory):

1. `cargo ndk -t arm64-v8a -t x86_64 -o ../android/app/src/main/jniLibs build --release -p flutterplay_android`.
   Set `ANDROID_NDK_HOME` to the NDK r30 path. Set `CARGO_NDK_PLATFORM=36` (the minimum SDK).
2. `cargo run -p uniffi-bindgen generate --library <path to the arm64 libflutterplay_android.so> --language kotlin --out-dir <generated dir>`.
   The library mode reads the metadata from the library. The UniFFI manual says the metadata does not depend on the architecture,
   but conditional code in the crate can change it. Use the arm64 library, because it is the release target.
3. Add the generated directory as a Kotlin source directory (AGP 9: `android.sourceSets["main"].kotlin.directories`).

Rules for the task: declare the inputs (the Rust sources and `Cargo.lock`) and the outputs (the `.so` files and the generated Kotlin)
so that Gradle skips the task when nothing changed. Make `preBuild` depend on `buildRust`. Use `--locked`.
Use the same `CARGO_HOME` and `RUSTUP_HOME` as the other builds on the builder (see STATE.md, "BUILDERS").

Dependencies of the app module: `net.java.dev.jna:jna:5.19.1@aar` (the UniFFI bindings need JNA 5.12.0 or newer),
`org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0`.
Release build (decided and done at A8): R8 code shrinking and resource shrinking are on (`optimization { enable = true }` in `buildTypes.release`,
`proguard-android-optimize.txt` of AGP 9, and `app/proguard-rules.pro`). The default file `proguard-android.txt` is not allowed in AGP 9.
The rules were checked against the libraries, not guessed:

- JNA 5.19.1 (AAR) has no consumer rules. The file keeps `com.sun.jna.**` and the classes that implement JNA types, and has `-dontwarn java.awt.**`
  (JNA refers to AWT; Android has none). The Kotlin configuration page of the UniFFI manual has no ProGuard section (the other pages were not checked). JNA finds structures, callbacks, and fields by name.
- The UniFFI bindings (`local.arae.flutterplay.core.**`) are kept with all members. They declare the JNA structures, the callback interfaces, and the library interface.
- `rustls-platform-verifier` 0.2.0 (AAR, the Kotlin part) has no consumer rules. The Rust library calls its classes through JNI, so R8 sees no use in Kotlin.
  The file keeps `org.rustls.platformverifier.**`. Check: `mapping.txt` maps these classes to themselves, and `usage.txt` does not list them.
- `TlsVerifier.startVerifier` (JNI, called by the Rust library): the file keeps the native methods of `TlsVerifier`.
- Media3 (common, datasource, datasource-okhttp, exoplayer, extractor), OkHttp 5.5.1, Coil, and AndroidX ship consumer rules. `configuration.txt` of the release build
  lists them as the source of rules (the file lists no rule from JNA or from rustls-platform-verifier, which is why the app has its own). No rule of the app was needed
  for these libraries, and `missing_rules.txt` is empty. The playback test of the release APK (plays through Media3 and OkHttp, with the notification) works.
- The navigation keys (`@Serializable` objects of Navigation 3): see section 14 for the restore test of the release build.

The check of a release APK is `tools/mobile/check-release.sh` (MOBILE_TESTING.md, "Release build"). The mapping file (`app/build/outputs/mapping/release/mapping.txt`)
is needed to read a stack trace of a release build. Keep it with the APK that you install.

## 6. Playback

### 6.1 Player

- Use ExoPlayer (`androidx.media3:media3-exoplayer:1.11.1`) in the `PlaybackService`. ExoPlayer runs on one thread
  (the application looper, the main thread). The `ExoAudioPlayer` receives calls from Rust threads and posts them to the main handler.
- The core gives the stream URL and the next URL (gapless). Use two media items in the player playlist.
- `PlayerEvents`: send `position` about every 250 ms while the song plays, and send `state` and `track_changed` from `Player.Listener`.
  Version 1 does not need the exact position of RUST_PLAN.md section 8 (that is for group playing).
- Audio attributes: `USAGE_MEDIA`, `CONTENT_TYPE_MUSIC`. Set `handleAudioFocus = true` and `handleAudioBecomingNoisy = true`.
  Set a wake mode (`setWakeMode(C.WAKE_MODE_NETWORK)`) so that the CPU and Wi-Fi stay on while the screen is off.
- Data source: `DefaultDataSource.Factory(context, OkHttpDataSource.Factory(...))`. The OkHttp factory comes from `media3-datasource-okhttp` and loads the `http` and `https` streams.
  The default source reads a file of the downloads (`MediaAddress.kt` turns the path from the core into a `file` address). Do not use `media3-datasource-cronet`
  (it needs Google services).

### 6.2 Service and session

- Decided at A5: the ExoPlayer does not live in the service. The core calls `AudioPlayer::load` from the first start of the app, and `Platform::player` is a factory that
  `Core::start` runs in `Application.onCreate`, long before any service exists. So `ExoAudioPlayer` belongs to the `Application` (`FlutterplayApplication.audio`) and creates its
  ExoPlayer at the first load (on the main thread). The `PlaybackService` of milestone A6 builds its `MediaSession` around that player (`ExoAudioPlayer.player()`),
  and it does not create or release the player. A6 needs no change of `ExoAudioPlayer`. The session shall not call the player directly: a forwarding player (`CoreSessionPlayer`, see "Decided at A6" below) sends
  play, pause, next, previous, and seek to the core commands, because the core holds the queue and the state.
- Class `PlaybackService : MediaSessionService`. Create the `MediaSession` in `onCreate` and add it with `addSession` (see "Decided at A6"). Release the session in `onDestroy`
  (the release does not release the player). Override `onGetSession`.
- Decided at A5: the user interface reads the state from the core (`CoreSession.player`) and sends commands to the core. It uses no `MediaController`. A second path
  to the engine would need a second source of truth. The notification (A6) uses the session.
- Engine events that the core does not know: audio focus and the headphones that are unplugged pause ExoPlayer by itself. `PlayerEvents` has no event for this.
  `ExoAudioPlayer` reports such a change to its owner, and the `Application` sends `pause` or `resume` to the core. This is a gap of the trait (RUST_PLAN.md, section 4.3).
  Tested at A6: a request for audio focus (`AUDIOFOCUS_GAIN`) from another component makes ExoPlayer pause, and the core shows "paused" (`PlaybackServiceTest`).
- The sources of Media3 1.11.1 and the official page (developer.android.com/media/media3/session/background-playback) say:
  - Manifest: the permissions `FOREGROUND_SERVICE` and `FOREGROUND_SERVICE_MEDIA_PLAYBACK`.
    The service element has `android:foregroundServiceType="mediaPlayback"`, `android:exported="true"`,
    and the intent filter action `androidx.media3.session.MediaSessionService`.
  - Also declare `POST_NOTIFICATIONS` (runtime permission on Android 13 and newer), `INTERNET`, `ACCESS_NETWORK_STATE`,
    and `WAKE_LOCK`. Ask for the notification permission before the first playback.
  - The service creates the media notification by itself. The notification cannot be removed while the service is in the foreground.
    After 10 minutes of pause, stop, or failure, the service leaves the foreground state.
- Playback continues after the user swipes the app away: this is the default of `MediaSessionService.onTaskRemoved`.
  The default code keeps the service if the service is in the foreground and a session plays. Otherwise it stops the service.
  This comes from the code in the sources of 1.11.1 and from the text of the page. Do not override `onTaskRemoved`.
- Stop by the user: the user stops playback with the media notification or with the foreground-service task list.
  - Add a custom session command "Stop" and show it as a media button in the notification (media button preferences of the session).
    The command pauses the player, clears the media items, and stops the service.
  - The list of active apps (the Task Manager, Android 13 and newer). Source: developer.android.com/develop/background-work/services/fgs/handle-user-stopping.
  When the user presses "Stop", the system removes the whole app from memory, removes the back stack, stops the media playback, removes the notification, and
  keeps the app in the history. The system sends no callback. Tested at A6 on the emulator `araeplay-api37` (Android 17): the "Stop" button of the
  dialog "Active apps" (the entry "N app is active" in the quick settings) and `adb shell cmd activity stop-app local.arae.flutterplay` give the same result.
  The process ends, the service and the notification are gone, and the exit reason is `REASON_USER_REQUESTED` (sub reason `STOP_APP`). After the next start
  of the app nothing plays and no service runs: the core does not resume playback by itself.
  The app does nothing for this case. It cannot, because there is no callback.

- Android 17 background audio hardening (target 37): an app with a foreground service that has "while-in-use" capabilities may play
  in the background. The Android page says that an app that uses `MediaSessionService` is not likely to be impacted.
  Start playback from the user interface (a visible activity) or from the media notification and the media buttons (they give the capability).
  Do not start playback from a boot receiver.
- The pill progress is a fill that a draw modifier paints (ANDROID_DESIGN.md, section 5.3). The pill uses no progress component.
- The pill and the player show state from the core `Update` stream only (the app has no `MediaController`, see A5 above). The core is the source of truth
  for the queue, the song, and the play state.

- Decided at A6 (the design of A5 holds; two things were added, because the app has no `MediaController`):
  - The app starts the service itself. A `MediaController` that binds is what normally creates a `MediaSessionService`. So `MainActivity` calls `startService`
    when the core reports loading or playing, while the activity is started (STARTED). The system allows this because an activity is visible.
    The service calls `addSession` in `onCreate`, because `onGetSession` runs only when a controller connects, and only an added session gets the media
    notification and the foreground state. The media buttons and the system media controls start the service by themselves (`onStartCommand`).
  - `CoreSessionPlayer` is a `ForwardingSimpleBasePlayer` around the ExoPlayer. It reads from ExoPlayer, and it sends every command to the core
    (`handleSetPlayWhenReady` for play and pause, `handleSeek` for next, previous, and seek), also the calls that Media3 makes itself
    (`pauseAllPlayersAndStopSelf` calls `setPlayWhenReady(false)`). It offers only these commands: play and pause, seek in the song, previous, next (when the core has a next
    song), and the read commands. A controller cannot change the media items, the modes, or the speed behind the back of the core. The service is exported,
    so this matters. The object lives as long as the application, because its constructor adds a listener to ExoPlayer that only `release` removes, and `release` would
    release ExoPlayer. It reads `isPlaying` from ExoPlayer, so the default `onTaskRemoved` sees the real state.
  - The title, artist, and album of the notification come from the queue of the core (`currentEntryId` joined to its `QueueRow`), because the media items have only a token and an
    address. The cover address of the metadata is `flutterplay-cover:<cover id>`. It has no login token, because other controller apps can read the metadata. `CoverBitmapLoader` (the
    bitmap loader of the session) asks the core for the real address and loads it through Coil, so the OkHttp client with the plain-HTTP rule and the cover caches apply.
  - The Stop command: `SessionCommand("local.arae.flutterplay.STOP")` and a `CommandButton` (`ICON_STOP`) in the media button preferences of the session. Trusted controllers (the media
    notification, the system, this app) get the command in `onConnectAsync`, because the default commands have no custom command and the button would be disabled. The command calls
    `pause`, then `queue_clear` of the core (the core unloads the file, ExoPlayer clears its items, and the notification goes), then `pauseAllPlayersAndStopSelf()`.
    Not `stopSelf()`: the service stays in the foreground state for 10 minutes after a pause, and `stopSelf()` ends the service only when playback is not ongoing.
  - `onTaskRemoved` is not overridden (tested, see "Done tests at A6" in MOBILE_TESTING.md).
  - Permission: `POST_NOTIFICATIONS` is asked once, before the first playback of a list (`rememberNotificationPermission`). Since A7 the fact "asked" is in DataStore (`notificationAsked`). The playback starts after the answer, also
    after a refusal. Notifications of media sessions are exempt from the permission (developer.android.com/develop/ui/views/notifications/notification-permission, "Exemptions"): tested with the
    permission denied, the service runs and the session plays (`PlaybackServiceTest`). Not checked by eye: the media controls of the system in that case.
  - Manifest: `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `POST_NOTIFICATIONS`, `INTERNET`, `ACCESS_NETWORK_STATE`, `WAKE_LOCK`. The service has `exported="true"`,
    `foregroundServiceType="mediaPlayback"` (the merged manifest shows `0x2`), and the action `androidx.media3.session.MediaSessionService`. The action `android.media.browse.MediaBrowserService` is
    not declared (it is for `MediaLibraryService`).
  - Known limits: if the user leaves the app in the moment between the press of "Play" and the first sound, the system can refuse the start of the foreground state
    (`ForegroundServiceStartNotAllowedException`). Media3 reports it to `MediaSessionService.Listener` (checked at A7 on the reference page of Media3 1.11.1: `onForegroundServiceStartNotAllowedException()`, called on the main thread, Android 12 and newer). Since A7 `PlaybackService` sets a listener that calls `pauseAllPlayersAndStopSelf()`: without the foreground state the service has no notification and the system can end the process, so the playback stops and the user starts it again from the app. After the 10 minutes of pause the service leaves the foreground state and stays started.

### 6.3 Output device and format chips

- Format: the core provides the song data (suffix, bit rate, sampling rate, bit depth). Fields that the server does not give do not show.
  For a transcoded stream the core reports the bit rate of the stream in `StreamInfo` (see section 9, "Playback quality").
- Output device: resolved at A5 (checked on developer.android.com/reference/android/media/MediaRouter2 on 2026-11-26). The class is `android.media.MediaRouter2`
  (API level 30). `getSystemController()` (API level 30) gives the controller of the system routes (phone speaker, wired headset, Bluetooth). Its `getSelectedRoutes()`
  gives the routes and `MediaRoute2Info.getName()` gives the name. The page says that a router with no registered route callback is not registered in the system and all its
  calls do nothing, so `OutputDevice` registers a `RouteCallback` (feature `FEATURE_LIVE_AUDIO`, no active scan) and a `ControllerCallback`.
  `showSystemOutputSwitcher()` (API level 34) opens the system output switcher. It returns false when the app is in the background. The page names a variant with a session token
  (version 36.1) that the system prefers. The variant with the token is used since A6 (`OutputDevice`): the service puts `MediaSession.getPlatformToken()` in `FlutterplayApplication.playbackSessionToken`.
  The reference page says "Added in version 36.1" for this variant, and `api-versions.xml` of `android-37.2` says `since="36.1"`. The minimum SDK is 36 (36.0), so the call is guarded with
  `Build.VERSION.SDK_INT_FULL >= Build.VERSION_CODES_FULL.BAKLAVA_1` (both exist since level 36). Without a token (no service) or on 36.0, the call without argument is used.
  An invalid token throws `IllegalArgumentException`: the code then uses the call without argument.
  The Android 17 page says that an app that uses the output switcher as its picker does not need the local network permission.

### 6.4 ReplayGain and lyrics

ReplayGain (milestone R). The core does all the work except the last step: it chooses the gain of each song (`ReplayGainSettings::gain_db`: the mode, the
preamp, the gain of songs without values, and the peak rule), and it gives the value in dB to the player with `LoadSpec.replaygain_db`, with
`NextTrackSpec.replaygain_db`, and with the new call `ForeignAudioPlayer.set_gain` (a change of the options while a song plays). The player applies the value.
Checked against the documentation of Media3 1.11.1 (developer.android.com, 2026-11-27):

- The ExoPlayer page lists no ReplayGain handling. ExoPlayer does not read the tags of a song, and the app turns no loudness feature on. So the core value is the only gain.
- `ExoPlayer.setVolume` takes 0 to 1 (`@FloatRange(from = 0, to = 1.0)`). It cannot raise a quiet song. `GainProcessor` of Media3 (`androidx.media3.common.audio`)
  takes a factor in the range 0 to 1 as well, and a `GainProvider` that does not change. So the app has its own `GainAudioProcessor` (`BaseAudioProcessor`).
- The processor is in the audio sink: `DefaultRenderersFactory.buildAudioSink` returns a `DefaultAudioSink` with `setAudioProcessors(arrayOf(gain))`.
  Per the documentation this is the same as `DefaultAudioProcessorChain(audioProcessors)`, so the speed (Sonic) still works. The documentation says that
  processing is not available with float output and not for passthrough or offload. The app turns none of them on. The processor handles 16-bit PCM and float PCM.
  It saturates 16-bit samples at full scale. A format that it does not handle makes it inactive (the song plays with no gain).
- The core calls `core.set_volume` for the user volume too. It stays at 1.0 (the phone has its own volume), so the two do not mix.
- Timing at a gapless change. The processor does not know the border between two songs. `ExoAudioPlayer` keeps the gain of each file by token and sets the gain of
  the new song at `onMediaItemTransition`. The audio sink holds a short buffer, so the first part of the new song (as long as the buffer of the sink; the length is not measured) can play with the gain of the old song.
  This is a known limit. It is not corrected, because Media3 gives no hook at the sample where the next file starts.
- The app keeps the options in DataStore (`ReplayGainSettings`: mode, preamp, songs without data, prevent clipping), and sends them with `set_replay_gain` at each start and at each change
  (`FlutterplayApplication.startAudioOptions`). The core does not keep them. The default is the mode "Off".
- Test hooks: `ExoAudioPlayer.appliedGainDb` and `gainProcessedBytes`. `ReplayGainTest` reads them.

Lyrics (milestone L). The core finds the lyrics (`Core::lyrics`, `flutterplay_core::lyrics`). The order of the sources: the files of the downloads (the downloader asks the same lookup
and stores the answer with each pinned song), then the server, then lrclib.net only when `set_lookup_on_lrclib(true)`. The server call is `getLyricsBySongId` when the server
lists the extension `songLyrics`, else the older `getLyrics` with the artist and the title (checked on opensubsonic.github.io/docs/endpoints/getlyricsbysongid: the parameter
`id`; the answer `lyricsList` with `structuredLyrics`, each with `lang`, `synced`, `offset`, and `line` entries with `start` in ms and `value`). The core applies `offset`, sorts the lines, and
keeps a bounded cache in memory (50 songs, "no lyrics" included). A failed lookup (no answer) is not kept.

- UniFFI: `CoreHandle.lyrics(song: SongRow): LyricsView` (async), with `Found { synced, lines }`, `NotFound`, and `Failed`. The word cues stay in the core. `set_lookup_on_lrclib(enabled)`.
  The Kotlin code calls `lyrics` on `Dispatchers.IO` (as the cover interceptor does for its core call).
- The line rule is in Kotlin too, for the screen: `currentLineIndex` (`LyricsState.kt`) is a copy of `current_line_index` of the core, with the same test vectors (`LyricsStateTest`).
  Reason: the screen needs the index at 4 steps each second, and a call over UniFFI for each step is not needed for a binary search.
- The UI is `LyricsPanel` in the player (ANDROID_DESIGN.md, section 7.8.1).

### 6.5 Play modes

The core has the logic of the modes (`flutterplay-queue` `PlaybackModes`, `flutterplay-playback` `PlaybackController`, and `flutterplay-core`). The app has no rule for them. It sets a mode and reads the state.

- Which mode is kept where. The core keeps no setting. As for ReplayGain (section 6.4), the app keeps the values that the user wants after a restart and sends them at each start and at each change:
  `AppSettings.playModes` (`PlayModeSettings`: `shuffleStyle`, `repeatCount`, `autoContinue`, `pitchCorrection`) in DataStore, and `FlutterplayApplication.startAudioOptions` sends each field with its own `distinctUntilChanged`
  collector. The screens (the overflow sheet, the sheet of the Queue screen, and Settings, Playback) write the setting through `PlayModeControls`. They never call the core for these four values.
  So there is one path from a tap to the core, and the player state shows the result. `stop after song` is a one-shot flag of the core: the screens call `set_stop_after_current` and nothing is kept.
  The shuffle and the repeat mode are not kept (as before this milestone).
- The player state. `PlayerView` carries the five values. A chip or a row reads them from `CoreSession.player`. A change that the core refuses or clamps (the repeat count) shows as the core has it.
- Pitch correction. The core sends `set_pitch_correction` to the player. (Found in this milestone: `SharedPlayer` of the core did not forward the call, so the player never got it. It forwards it now. A test of the handle checks the call.) `ExoAudioPlayer.applySpeed` already sets `PlaybackParameters(speed, pitch)` with the pitch 1 when the correction is on and the speed when it is off
  (the class `PlaybackParameters` of Media3 1.11.1 has the constructor `PlaybackParameters(float speed, float pitch)`).
- Gapless playback and the modes. The core decides the next song (`NextTrackSpec` through `set_next`). A change of the repeat mode, the repeat count, the shuffle style, or the stop flag changes that decision,
  and the core sends `set_next` again, so the player does not play a song that the core no longer wants. `PlayModesTest` checks this on the emulator for the stop flag and the repeat count, and a test of the core (`playback_modes.rs`) checks the `set_next` calls.
- Play similar. `play_similar` needs a full `Song` as the seed. The handle reads it from the cache (`song_details`). The core asks the server (`getSimilarSongs2`), and it replaces the queue.
  The fake server answers `getSimilarSongs2` with songs only when the control field `similarSongsAvailable` is true. Its answer and the answer of `getRandomSongs` (used by "Add similar at end") are the last songs of the library, last first.
- The messages of the modes come from `notices.rs` (`NoSimilarSongs`, `SimilarFailed`, and the existing `OfflineNotPossible`).

## 7. Network and security

### 7.1 Local network permission (target 37)

- For apps that target Android 17 (API 37), the system blocks traffic to local network addresses by default.
  The runtime permission `ACCESS_LOCAL_NETWORK` (group `NEARBY_DEVICES`) gives access.
  The restriction applies to all networking APIs, including native sockets and libraries (the page developer.android.com/privacy-and-security/local-network-permission).
  A TCP connection that the system blocks times out.
- A Navidrome server on the home network is a local network address. The app shall declare the permission in the manifest and ask for it
  at run time before the first connection to a local address (at sign in). Do this in the sign-in flow when the address is a private or `.local` address.
  Handle denial: show an error that tells the user to allow "Nearby devices" in the app settings.
- If the user already granted another permission of the group `NEARBY_DEVICES`, the system does not ask again.
- Which addresses the system counts as local: the page does not give a list. Tested at A3 on the emulator `araeplay-api37` (Android 17):
  - A connection to `10.0.2.2` (the host, a private address) with the permission denied: the OS blocks it. The core gets `Unreachable`
    after 20 seconds (the time-out of the transport). With the permission granted, the same connection works at once.
  - A connection to `127.0.0.1` (the fake server bridge) works with the permission denied. Loopback is not blocked.
  - Not tested: other ranges (link-local, 100.64.0.0/10, IPv6) and `.local` names. They are in the rule of `LocalNetwork` because the page says
    that `.local` names count and the ranges are private by their RFCs.
- Implementation (A3): `LocalNetwork.addressIsLocal` resolves the host off the main thread (a DNS request to a local DNS server is not blocked),
  then checks the addresses: IPv4 private (10/8, 172.16/12, 192.168/16), link-local (169.254/16), 100.64/10, IPv6 fc00::/7 and fe80::/10,
  and names that end in `.local`. Loopback does not count. The `SignInViewModel` checks the permission before it connects, and asks if needed.
  After a denial the screen shows the error "Allow Nearby devices ...". The user can try again: the system then asks again, or refuses at once.

### 7.2 Plain HTTP

Facts from developer.android.com/privacy-and-security/security-config:

- From Android 9 (API 28), cleartext traffic is off by default for apps that target API 28 or newer.
- The network security config is a static XML file in the APK. The `domain-config` entries name domains at build time.
  The page gives no way to add a domain at run time. The user enters the server address at run time, so a `domain-config` list cannot work.
- To allow cleartext for any destination, set `cleartextTrafficPermitted="true"` in `base-config`.

Decision:

1. Set `<base-config cleartextTrafficPermitted="true">` in `res/xml/network_security_config.xml`. Reference the file in the manifest.
2. The app enforces the rule "plain HTTP only after the user confirmed that address". Three places enforce it:
   - the Rust core (`reqwest` and the stream and cover URL builders): refuse an `http://` URL whose scheme, host, and port are not confirmed;
   - the OkHttp client of the Media3 data source: an interceptor that fails an `http` request for an unconfirmed address;
   - the Coil network fetcher (OkHttp): the same interceptor.
3. The core stores the confirmation for each address (as on desktop). The sign-in screen asks for it.
4. The Android page does not say which networking stacks honour the network security config. Tested at A3 on the emulator
   (`CleartextConfigTest`, and `SignInFlowTest` with `cleartextTrafficPermitted="false"` as an experiment):
   - OkHttp honours it. With `false`, a request to `10.0.2.2` fails with "CLEARTEXT communication to 10.0.2.2 not permitted by network
     security policy". With `true`, it works. Plain HTTP to loopback (127.0.0.1) works with both values.
   - The Rust sockets (reqwest in the core) do not use it. The sign in worked with `false` and with `true`.
   - So the app cannot rely on the config for the core. The core enforces the confirmation itself.
5. How the three places work now (A3):
   - Core: `Command::Connect` for an `http` address that the user did not confirm sends no request. The core waits for `ConfirmPlainHttp`.
     It saves the confirmation in the profile (the whole address text, as the desktop app does). A changed address (also a changed port) asks again.
     Tests: `core_tests/plain_http.rs`. The stream and cover URLs come from the address of the open session, so they are always confirmed.
   - OkHttp: `PlainHttpInterceptor` (a network interceptor, so each redirect is checked) asks `CoreHandle.allows_request`. This allows `https`, and an `http`
     address with the same scheme, host, and port as the open session. `createHttpClient` makes the client. Tests: `PlainHttpInterceptorTest`.
   - Coil: not needed at A3 (no cover is shown). Milestone A4 gives Coil the client of `FlutterplayApplication.httpClient`. Milestone A5 gives it to Media3.
   - Redirects in the core (gap from A3, closed): the redirect rule of the reqwest transport (`flutterplay_api`, shared with the desktop app) stops a redirect
     from `https` to `http`. It also stops a redirect from an `http` address to another `http` origin (scheme, host, and port) unless the user confirmed that origin.
     A redirect inside the same origin and a redirect from `http` to `https` go on. The transport holds `ConfirmedOrigins`. The core fills it from the profile of
     the open session with the rule of `ServerProfile` (`set_profile`), and clears it when the session ends. A blocked redirect gives a `Network` error with the code
     `network_code::UNCONFIRMED_REDIRECT` and the text "Blocked redirect: the server redirects to an http address that you did not confirm".
     The UI shows it like the other network errors. Tests: `flutterplay-api/tests/redirects.rs`.
   - Redirects of downloads (gap F14 of [OFFLINE_DESIGN.md](OFFLINE_DESIGN.md), closed at O1): the downloader of the core (`ReqwestDownloader`, reqwest) uses the same
     function (`flutterplay_api::redirect_policy`) with a clone of the same `ConfirmedOrigins`. A blocked redirect gives a failed file with the code `Network`
     (the downloader shows no other code for a failed transfer). Tests: `flutterplay-offline/tests/redirects.rs` (http cases) and `flutterplay-api/tests/redirects.rs` (https cases).

Android 17 changes for apps that target 37: Certificate Transparency is on by default (certificates from public CAs are logged,
so Let's Encrypt and similar work). Certificates from user-added CAs are exempt by default. Encrypted Client Hello is on when the library supports it.
Version 1 trusts the system CAs. It has no screen for custom CAs.

### 7.3 Secret store (Keystore)

- `KeystoreSecretStore` implements the `SecretStore` trait (async get, put, delete by key).
- Create one AES-256 key in the `AndroidKeyStore` provider (`KeyGenParameterSpec`, `GCM`, no user authentication, key not exportable).
  Use a hardware-backed key (StrongBox where the device has it, otherwise the TEE). Pixel devices have both.
- Encrypt each secret with AES-GCM (random IV for each value). Store IV and cipher text in a private file or in DataStore.
  The core never writes a password to a file or to the SQLite database (RUST_PLAN.md section 9).
- Use the platform API (`java.security.KeyStore`, `javax.crypto.Cipher`). Do not add a library.
- Backup: exclude the secret file from the auto backup (`android:allowBackup="false"` for version 1).
- Implementation (A3): `KeystoreSecretStore` uses `KeyGenerator` with `KeyGenParameterSpec` (GCM, no padding, 256 bits, StrongBox first, and the
  key again without StrongBox after a `StrongBoxUnavailableException`). Encryption uses no own IV: the Keystore makes a random IV (`cipher.iv`).
  Decryption uses `GCMParameterSpec(128, iv)`. The name of the secret is authenticated data. Each secret is a file in `noBackupFilesDir/secrets/`
  (written with `AtomicFile`): IV length, IV, cipher text. A lost key gives "no secret", and a changed file gives a failure. Tests: `KeystoreSecretStoreTest`.
  The UniFFI bindings cannot name a field `message` in an error (Kotlin 2.4 reports a conflict with `Throwable.message`), so `SecretFailure::Failed` has the field `reason`.

### 7.4 TLS (rustls-platform-verifier)

- The core uses reqwest with rustls. reqwest 0.13 creates `rustls_platform_verifier::Verifier` (the certificate checker of the system)
  when the client starts. On Android the verifier calls the JVM, so it needs the application context and a small Kotlin component.
  Source: the README and `src/android.rs` of `rustls-platform-verifier` 0.7.1.
- Setup (A3): `rust/crates/flutterplay-android/src/tls.rs` has the JNI function `start_verifier` (macro `jni_mangle`). It calls
  `rustls_platform_verifier::android::init_with_env`. Kotlin: `TlsVerifier.start(context)` loads the library with `System.loadLibrary` (JNA does not bind
  JNI methods) and calls it. `FlutterplayApplication.onCreate` calls it before it starts the core. Without it the TLS path panics.
- Gradle: the AAR `org.rustls:rustls-platform-verifier` has the version of the crate `rustls-platform-verifier-android` in `Cargo.lock` (the build file
  reads it). The Maven repository of the project is in `settings.gradle.kts`, limited to the group `org.rustls`. There is no R8 rule yet (no minification).
- Tested on the emulator (by hand, against public hosts; no host name is in the repository): a sign in to a public https host gets through the TLS
  handshake (the error is "the server gave an answer that the app cannot use"). A sign in to a host with a self-signed certificate shows
  "The certificate of the server is not trusted". Not tested: an https login that succeeds, because `flutterplay-fakeserver` has no TLS option
  (the C++ `MockHttpServer` can do TLS with the test certificate, but the binary does not expose it, and the system would not trust that certificate).

## 8. Images and colours

- Covers: Coil 3.6.3 (`coil-compose`, `coil-network-okhttp`). The core builds the cover URL. Use the same OkHttp client as the player
  (with the plain-HTTP interceptor). Size the request to the displayed size.
  Implementation (A4): `FlutterplayApplication` is the `SingletonImageLoader.Factory`. The loader has `OkHttpNetworkFetcherFactory` with
  `FlutterplayApplication.httpClient` and a disk cache of 128 MiB in `cacheDir/covers`. `CoverImage` asks the core for the address with the smallest
  server size (64, 128, 256, 512, or 1024 pixels) that is not below the displayed width. Each address has a new login salt, so the address cannot be
  the cache key. The request sets `memoryCacheKey` and `diskCacheKey` from the server, the cover id, and the size. The address holds the token:
  the app installs no Coil logger and logs no address.
- Colour sources (`ui/theme/`, `ColorSource`): `Wallpaper`, `Seed(argb)`, and `AlbumArt(cover)`. `buildColorScheme(context, source, dark, pureBlack)`
  is the one function that builds every scheme of the app. `FlutterplayTheme` calls it.
  - Wallpaper: `dynamicLightColorScheme(context)` and `dynamicDarkColorScheme(context)`.
  - Seed: the Rust function `material_palette_from_seed`. The six presets are in `SeedPresets` (the hues of the mockup). The custom colour comes with A7.
  - Album art: `CoverPixels.fromBitmap` scales the cover to 128 by 128 px and gives RGBA bytes (not premultiplied) to
    `material_palette_from_image`. A song with no cover gives the scheme of the default seed.
  - `toColorScheme` only maps the roles of the Rust record to a Compose `ColorScheme`. Kotlin has no colour calculation.
    The fixed roles (`primaryFixed` and others) keep the baseline values, because the app does not use them.
  - Pure black (dark mode only): `ColorScheme.pureBlack()` moves each container to the next darker container. This is a remapping of finished roles.
- The contrast rule is tested for every scheme that `buildColorScheme` builds: wallpaper, the six seed presets, black and white seeds,
  album art (orange, blue, grey, no cover), each in light, dark, and pure black. The test runs on the emulator
  (`ColorSchemesContrastTest`), because the wallpaper colours need the system and the other colours need the Rust library.
  `RustColorSchemeTest` (JVM) checks the mapping of the roles.
- The Rust call for an album cover runs in a coroutine on `Dispatchers.Default` (A4). `FlutterplayTheme` keeps the scheme that it has until the new one is
  ready. The wallpaper and the seed schemes are fast and build in the composition. `buildColorScheme` stays synchronous for the tests.

## 9. State and navigation in the app

- One `ViewModel` for each screen. The `ViewModel` collects the flows of the core (`StateFlow`) and exposes immutable UI state.
- Settings of the UI (colour source, seed, mode, pure black, bottom bar tabs and order, Home grid) live in DataStore (preferences).
  The server profile and the playback state live in the core.
- Navigation (decided at milestone A2): Navigation 3 (`androidx.navigation3` 1.2.2, stable). The app owns the back stack
  (`rememberNavBackStack`, keys are `@Serializable` objects that implement `NavKey`) and `NavDisplay` shows the top key.
  Reasons: the stack survives a configuration change and process death with no own code; `NavDisplay` handles the back gesture
  and the predictive back animation (milestone A8 needs both); it can scope a `ViewModel` to one entry
  (`lifecycle-viewmodel-navigation3`, 2.11.1, added at A4: `NavDisplay` gets `rememberViewModelStoreNavEntryDecorator`). A hand made back stack in a
  `ViewModel` would need the same code for saving and for the back gesture.
  The structure: the seven tabs are `Destination` keys. A tab key sits above `Home` in the stack, so back from a tab shows Home.
  Detail screens are keys above the tab. The bottom bar and the pill are outside `NavDisplay`, so they stay while a screen changes.
  A destination that has no bar (Settings and its sub-screens) sets `showsBar = false` in `Tab`.
- A4: the lists and the detail screens are keys above a tab (`Albums`, `Artists`, `Songs`, `Genres`, `GenreAlbums`, `AlbumList`, `AlbumDetail`,
  `ArtistDetail`, `PlaylistDetail`). The tab that the bar shows is the last tab key of the stack (`Tab.ofStack`). A tap on a tab that the stack holds
  closes the screens above it. Each entry has its own `ViewModel`.
- The player screen is a layer over the app. It is not a navigation destination. A swipe down or the back gesture closes it.
- Edge-to-edge display with real window insets. Do not hard-code the status bar and the gesture area sizes.

- Decided at A7 (Settings):
  - DataStore (preferences, `androidx.datastore:datastore-preferences` 1.3.0, checked against the DataStore page and the Maven metadata) holds all settings of the UI in the file `settings`
    (`SettingsRepository`, one instance in `FlutterplayApplication`; the keys are in `AppSettings.kt`). The value `AppSettings` is plain data in one `StateFlow`. `FlutterplayRoot` waits for the first
    read, then provides the values with `LocalSettings`, so a change shows in Home, the bar, the pill, and the player at once. A damaged file gives the defaults.
    The lists (tabs, tiles, sections) are one text each (`Name:1,Name:0`); a name that a later version adds goes to the end, an unknown name goes.
  - The bottom bar editor keeps 2 to 4 tabs on (`AppSettings.withTab`). The drag handle is the hand made drag of the Queue screen. No library.
  - Playback quality: DataStore keeps two sets, each with a maximum bit rate (Original, 320, 256, 192, 128, 96) and a transcode format (Server default, MP3, Opus):
    `wifi_*` and `mobile_*` (`AppSettings.wifi` and `AppSettings.mobile`, the class `StreamQuality`). The old keys `max_bit_rate` and `transcode_format` are the start value of both sets
    when a new key is missing (`SettingsKeys.read`), and the next write removes them. The core keeps one active pair (`Shared`), as before. It does not know the networks.
    `FlutterplayApplication` sends the active pair with the one call `CoreHandle.set_stream_quality` (`StreamFormatView`, the command `SetStreamQuality`: the limit and the format change together, so a stream address never mixes the new limit with the old format) at the start
    and at each change of the settings or the network. The core adds `maxBitRate` and `format=mp3` or `format=opus` to each stream address. The server default adds no format of this setting.
    The address of a stream without a limit and without a format keeps `format=raw` (the original file). The address of a stream with a limit and the server default has `maxBitRate` and no `format`.
    The two settings go together: `maxBitRate=128&format=opus`. A change applies to the next stream address (the core refreshes the address of the next song). The song that plays goes on.
  - The active set: `NetworkMeter` (package `network`) registers `ConnectivityManager.registerDefaultNetworkCallback` (permission `ACCESS_NETWORK_STATE`) and reads `NetworkCapabilities.hasCapability(NET_CAPABILITY_NOT_METERED)` in `onCapabilitiesChanged`. The reference pages (checked on 2026-11-26) say: since Android 8 the system calls `onCapabilitiesChanged` right after `onAvailable`; `onLost` of a default-network callback comes only when no other network satisfies the request. `NET_CAPABILITY_TEMPORARILY_NOT_METERED` (API 30) is for networks that are metered in general and unmetered for now; the page says that most apps shall use `NET_CAPABILITY_NOT_METERED`, so the rule ignores the other one. A network without the capability is metered and uses the set "Mobile data".
    The rule is used instead of the transport type (`TRANSPORT_WIFI`, `TRANSPORT_CELLULAR`) because it is the signal of the system for "this network costs data": it also covers a Wi-Fi hotspot that the user marked as metered,
    roaming, and Ethernet or a VPN over Wi-Fi without a limit. The value is "metered" until the system reports a network. `activeStreamQuality` (pure, `data/StreamQuality.kt`) combines the settings and the state of the network
    and repeats no value. `FlutterplayApplication.streamQuality` shows a set only after the core has it; the chip of the player and the tests read it. The test seam is `NetworkMeter.forceMetered`.
  - The chip of a transcoded stream: `stream_is_transcoded` (Rust, the rule of the core: a limit is set and the bit rate of the song is above it, or a format is set and the suffix of the file of the song is another format; `seek_url` uses the same rule). The chip then shows the chosen format (or the delivered codec for the server default) and
    bit rate from `StreamView`, the note "(transcoded)", and the colour `tertiary-container`. The core fills the bit rate when the player reports none (`stream_bit_rate` in `stream_urls.rs`): the rate of the player, else the limit of the stream, else the default rate of the format (MP3 192, Opus 128, the default transcodings of Navidrome), and for a stream that the server sends as it is, the rate of the file. The chip shows no number when none is known. The fake server serves a WAV click track whatever the limit or the format is, so the instrumented test checks the note.
    The fake server logs the `format` and the `maxBitRate` of each "stream" request (`streamCalls` in the control state), and `SettingsTest` reads the log to check the address.
  - Cache: the Coil disk cache (`FlutterplayApplication.coverCache`) shows its size and clears (with the memory cache). The limit (64 MiB to 1 GiB) is read when the cache is built, so a new limit
    applies at the next start (`DiskCache.maxSize` is read only). The core has no call to clear or measure its own cache, so Settings does not show it.
  - Album art as colour source works now: `rememberCurrentCoverPixels` loads the cover of the current song (`loadCoverBitmap`, shared with the notification) and gives the pixels to the theme.
    The custom seed colour is the seventh swatch (hue slider and hex field, ANDROID_DESIGN.md section 6). The image of the design shows six swatches.
  - Server page: address, user, the confirmation of plain HTTP (only for an `http` address), and "Sign out" with a confirmation dialog.
  - The debug start options (`theme_mode` and others) are gone with `ShellInput`: tests write the settings through `FlutterplayApplication.settings`.

### 9.1 Press feedback and popups (decided after A8)

Cause of the square rectangle that a user saw behind the play key of the pill and behind the active tab: a custom key used `clickable` or
`selectable` on its outer 48 dp box with no clip. The default indication of Material 3 (the ripple of the theme) draws in the whole box, so the
state layer was a square behind the rounded shape. Material 3 Expressive gives no state layer to a custom element. The feedback of a press is a
spring: the shape morphs, the element scales a little, and a faint container fades in. The code of the app follows this rule:

- Material 3 components use their own expressive overloads with `shapes` (`IconButtonDefaults.shapes()`, `IconButtonDefaults.toggleableShapes()`,
  `ButtonDefaults.shapes()`, `FilterChipDefaults.shapes()`, `SplitButtonDefaults.*ShapesFor`, `ButtonGroupDefaults.connected*ButtonShapes()`).
  `ButtonGroup` items use `Modifier.animateWidth(interactionSource)`. The component keeps its own press indication, and the ripple of a
  component is always clipped to the shape of the component.
- Custom elements use the shared code in `ui/common/PressFeedback.kt`: `PressFeedback` (the visual part: morphing shape, scale, container, focus ring),
  `PressArea` (a hit area with a visual part inside, for keys), `PressSurface`, `PressToggleSurface`, and `PressSelectSurface` (a whole row, tile, or card),
  and the modifiers `pressClickable`, `pressToggleable`, `pressSelectable` (they set `indication = null`). `PressShapes` holds the rest shape and the pressed shape.
  Each corner morphs on its own. The springs come from `MaterialTheme.motionScheme` (`fastSpatialSpec`, `fastEffectsSpec`).
  The animated values are read while the element draws, so a press does not recompose a screen.
  A focused element shows a ring inside its shape. A drag handle reports its drag as a press (`rememberDragPress`).
- A list row uses `PressSurface` with a faint container of the text colour in a shape that morphs from a pill (28 dp) to 16 dp. Material 3 gives
  `ListItem` the same pattern (a pressed shape). The rows of the app have their own layouts, so they use the shared surface and not `ListItem`.
- Do not use `Modifier.clickable` with the default indication, and do not use `Surface(onClick)`, in new code. Use the shared code.
- The test `PressFeedbackTest` holds a finger on a key and compares pixels (outside the shape, the shape while pressed, the pill, and the bar).

Cause of the colour fill of the pill when the play key is pressed: `positionNow` moved the last position sample forward by the time since the sample
whenever the core said "playing". The core says "playing" before the player sends the first sample after a pause. The sample was then as old as the pause,
so the position jumped by the length of the pause and the progress fill of the pill went wide for up to one step (250 ms). `extrapolatePosition` now moves
only a fresh sample (not older than three steps of the player). `ExtrapolatePositionTest` and `PressFeedbackTest#theSongPositionDoesNotJumpWhenPlayStarts` check it.

Reorder by drag (decided at the playlist milestone): `ui/common/RowDrag.kt` holds the code that the Queue screen and the playlist screen share. `RowDragState` keeps the finger offset of one row.
`DragHandle` draws the handle and reports the drag as a press. `Modifier.draggedRow` moves the row. `Modifier.moveActions` gives a screen reader "Move up" and "Move down". The index maths is in `ReorderMath.kt`
(`rowsMoved`, `targetRow`, `moved`) and has JVM tests. The Queue rows settle with a spring after the drop, because the list moves them to their new place with `animateItem`. The rows of a playlist have the index as key
(a playlist can hold a song twice), so they do not travel: `settles = false` and the row jumps. `PagedList.move` changes the loaded pages at once. The next `refresh` brings the order that the core stored.

Popups (Compose Material3 1.5.0, names checked in the sources `Menu.kt`, `MenuDefaults.kt`, `SheetDefaults.kt`, `AlertDialog.kt`):

- Every menu uses `AppMenu` or `AppMenuPopup` (`ui/common/Popups.kt`). They use `DropdownMenuPopup`, one `DropdownMenuGroup` with `MenuDefaults.groupShape`,
  and items with `MenuDefaults.itemShape` (`DropdownMenuItem` with `shape`, `SelectableDropdownMenuItem` for a choice such as the speed and the sort field).
  The menus are: More (bottom bar), song menu, the menu on the cover of an album, the playlist menu, the sort menu, the account menu, the speed menu,
  the sleep menu, and the menu of the split button. `DropdownMenu` (plain) is not used any more.
- The bottom sheets (overflow sheet, playlist picker) use `SheetShape`: top corners of 44 dp, the value of the player panel.
- The dialogs (new playlist and rename: `NameDialog`; delete a playlist and sign out: `ConfirmDialog`; colour) use `AlertDialog` with the default shape (`AlertDialogDefaults.shape`, 28 dp, the Expressive value) and
  buttons with `ButtonDefaults.shapes()`.

### 9.2 Motion (decided after the motion round)

The motion scheme of the app is Material 3 Expressive. `AppMotionScheme` (`ui/theme/Motion.kt`) is `MotionScheme.expressive()`.
`FlutterplayTheme` passes it to `MaterialExpressiveTheme` explicitly. (`MaterialExpressiveTheme` uses the expressive scheme without the
argument, but only at the top of a tree. The app sets it, so the tree does not depend on that rule.) The sources of Material3 1.5.0 give the springs:
spatial specs are `fast` (damping 0.6, stiffness 800), `default` (0.8, 380) and `slow` (0.8, 200). Effects specs are `fast` (1.0, 3800),
`default` (1.0, 1600) and `slow` (1.0, 800). A spatial spec can overshoot, an effects spec cannot.

Rule: a position, a size, a scale, or a shape uses a spatial spec. A colour or an alpha uses an effects spec. Code that needs a spec reads
`MaterialTheme.motionScheme`. The code of the app has no `tween` and no default spring of Compose, with the exceptions in the last list below. One more default remains: the `AnimatedContent` of the player panel and of `SwappedIcon` keep the default `SizeTransform` of Compose (a spring). It has no visible effect, because the content has the same size in both states.

| Motion | Where | Spec |
|---|---|---|
| Press feedback (shape, scale, container) | `PressFeedback.kt` (section 9.1) | `fastSpatialSpec` for the shape and the scale, `fastEffectsSpec` for the colour |
| Screen opens above a screen | `NavTransitions.forward` | `defaultSpatialSpec` (slide by a quarter of the width), `defaultEffectsSpec` (alpha). The screen below slides by a sixth of the width |
| Screen closes (a button) | `NavTransitions.back` | the same specs in the other direction |
| Change between two tabs | `NavTransitions.forward` and `back` (the entries of the tabs have the metadata `TabMetadata`) | `defaultSpatialSpec` (scale from 0.92), `defaultEffectsSpec` (fade in), `fastEffectsSpec` (fade out). Peers have no direction |
| Back gesture on a screen | `NavTransitions.predictiveBack` | The screen follows the finger: it scales to 0.9 and slides out. No fade. See the exceptions |
| Round corner of a leaving screen | `ScreenFrame` (decorator of every entry) | `fastSpatialSpec` (0 to 28 dp) |
| Bottom bar and pill hide and show | `FlutterplayApp` | `defaultSpatialSpec` (slide), the pill also scales from 0.9 |
| Active tab: indicator, width of the slots | `BottomBar` | `defaultSpatialSpec`. One indicator sits behind the slots. Its place and its width are the mean of the slot rectangles, weighted by the active share of each slot, so it slides and changes its width with the overshoot of the spring |
| Label and icon colour of a tab | `BottomBar` | the same spring (the share of the label is the active share) |
| A slot that enters the bar later | `BottomBar` (`rememberPresence`) | `defaultSpatialSpec` (the weight grows from 0) |
| Player layer opens and closes | `PlayerLayer` | `defaultSpatialSpec` for the fraction of the container (bounds of the pill to the display, corner 20 dp to 0, colour of the pill to `surface`). The content shows between 20 and 60 percent of the fraction |
| Back gesture on the player | `PlayerLayer` | The finger sets the scale (down to 0.88 around the pill) and the corner (up to 40 dp). A cancel moves the layer back with `defaultSpatialSpec`. A commit closes the layer into the pill |
| Queue panel of the player (expand and collapse) | `PlayerScreen` (`AnimatedContent`) | `defaultSpatialSpec` (scale from 0.94), `defaultEffectsSpec` and `fastEffectsSpec` (alpha). A back gesture shrinks the panel (down to 0.92) |
| Items of a lazy list (insert, remove, move) | `itemMotion()` in `ListMotion.kt` | `defaultSpatialSpec` (place), `defaultEffectsSpec` (fade in), `fastEffectsSpec` (fade out) |
| Drop of a dragged row (Queue, Settings lists) | `UpNextRow`, `SettingsComponents` | `defaultSpatialSpec` |
| Play and pause icon | `PlayPauseIcon` | `fastSpatialSpec`: the triangle splits into two bars |
| Heart | `AnimatedHeart` | `fastSpatialSpec`: the filled heart grows from the centre |
| Shuffle and repeat keys | `QuietKey` | `fastSpatialSpec` (shape from the circle to a rounded square), `fastEffectsSpec` (container and icon colour). The icon swap of repeat uses `SwappedIcon` (`fastSpatialSpec` and `fastEffectsSpec`) |
| Thumb of the progress line | `SeekBar` | `fastSpatialSpec` (the width goes from 4 dp to 2 dp while the finger drags) |
| Wave of the progress line | `LinearWavyProgressIndicator` | The component animates its amplitude by itself (a `tween` inside Material3), so the wave flattens when the song pauses |
| Colours of the theme | `animateColorScheme` (`FlutterplayTheme.kt`) and `ColorScheme.lerp` | `ThemeColorSpec` (see the exceptions) |
| Cover image | `CoverImage` | The crossfade of Coil, 300 ms times the animation scale of the system (see the exceptions) |
| Loading | `LoadingIndicator` (lists, the button of the sign-in screen) | The component |
| Menus | `DropdownMenuPopup` | Material3: `FastSpatial` (scale) and `FastEffects` (alpha) |
| Bottom sheets | `ModalBottomSheet` | Material3: the scrim uses `DefaultEffects`. The sheet settles with a `tween` of 300 ms (`BottomSheetAnimationSpec` in `SheetDefaults.kt`, a comment there says that this stops the overshoot of springs). The app cannot change it |
| Dialogs | `AlertDialog` | Material3 has no enter or exit animation for the dialog (the window of the system shows it) |

The animation scale of the system (`Settings.Global.ANIMATOR_DURATION_SCALE`): the Compose animations read it. With the scale 0 a spring ends at once.
The one code that does not read it by itself is the crossfade of Coil (it measures time on its own): `CoverImage` multiplies its duration by the
scale, so the scale 0 gives no fade. The test `ThemeFadeTest` steps the clock of the composition, so it does not depend on the scale.

Exceptions to the rule (each has a reason):

- The colour of the theme (`ThemeColorSpec`): a spring with damping 1.0 like the effects specs and the stiffness 100. The effects specs of the
  motion scheme (1600 and 800) end within 0.2 s, which reads as a switch and not as a fade. A cross-fade of the whole scheme from one album to the next
  needs about 0.5 s. `defaultEffectsSpec` is not used here for this reason.
- The back gesture on a screen: Navigation 3 moves the transition with the finger (it seeks the transition by the progress of the gesture). The
  specs of `predictiveBack` only give the curve of the move. A spring would move the screen too far at the start of the gesture, so the slide uses an
  ease (progress squared) and the scale is linear. These two use `tween` with an easing, and the duration (300 ms) only scales the time that
  Navigation 3 needs for the end. The end itself (after the finger lifts) is a `tween` of the remaining time in `NavDisplay` (1.2.2). The app cannot
  change it.
- Wave, sheet, and dialog: see the table (Material3 code).

Checks: `ThemeFadeTest` (the colours go through the middle frames), `ColorSchemeLerpTest` (every role of the scheme moves), `SeekTest` (a seek never shows the
old position again), `PressSurfaceClipTest`. The stage for screenshots in the middle of a motion is `MotionStageTest` (MOBILE_TESTING.md, "Motion screenshots").

The seek of the progress line: `CoreSession.seek` starts a `SeekHold` (`data/SeekHold.kt`). The hold keeps the target as the shown position until a sample is
within 250 ms of the target or 1.5 s have passed. Before the fix, the line showed the position of the player again when the finger lifted, and the player
still reported the old position (the core also moves the old sample forward), so the line went back for a moment.

Clip of a press surface: `PressSurface` and the other surfaces of the family draw their container in the shape but do not clip their content
(`PressFeedback(clipContent = false)`). A card whose text sits at the left edge of the last line was cut by the round corner of the clip (the first letter of the
artist line of an album card). `PressFeedback` itself (pill, keys) still clips, because a key has no content at the corners.

### 9.3 Fast scroller and random-access lists

A long list has a fast scroller: a thin thumb at the right edge with a bubble that shows the letter of the section.
Material3 1.5.0 and Foundation 1.13 have only `Modifier.nonInteractiveScrollbar` (it draws and takes no touch), so the app has its own code.

Core: `CoreHandle.sections(kind: ListKind, filter: ListFilter)` gives a list of `SectionStart(letter, offset)`. The store makes it with one SQL query
(`LibraryStore::sections`): it reads the first character of `sort_key` of each row in the order of the list, and it groups the rows in runs of the same letter.
A letter that comes twice in the order (a symbol that sorts after `z`, the section `#`) gives two sections, and the list shows a header at the start of each.
The function `section_of` of the store crate (`flutterplay-store`, `sort.rs`) is the only rule for the letter. The rows (`AlbumRow.section` and the others) and the index use it,
so they cannot disagree. The answer is empty when the order is not by name (the ORDER BY of the query does not start with `sort_key`): a year, a count, the order of an album or of a playlist.
Kotlin has no sort rule. An empty index means that the list has no letters, no headers, and no bubble.

Random access: the list queries already read any `offset` and `limit` (SQL `LIMIT` and `OFFSET`). `PagedList` knows the total after the first page. It keeps the pages in a map by page index
and reads the page that holds a requested row (`request`), and the next page or the page before when the row is near the edge of its page. The first read gets the first page and the section index in one step,
so the headers and the rows come together. A request cancels the reads of pages that are more than one page away (the user dragged far). A change of the library (`refresh`) reads the pages
around the place that the screen shows and the section index again, and replaces the pages in one step: the old rows stay on the screen until the new ones arrive, and the other pages are dropped.
A new sort or filter (`reset`) drops everything. Late answers of an old generation are ignored.

Items: `ListLayout` (pure class) maps the rows and the headers of the section index to the items of the lazy list: a header is an item before the first row of its section. It does not use the rows that are loaded,
so the number of items is fixed from the first page. The key of a row is its offset, and the key of a header is `section-<item>`: a placeholder and the real row at the same offset have the same key, so `itemMotion()` shows no fade
when a page arrives. A row that is not loaded shows `ListRowPlaceholder` or `AlbumCardPlaceholder` (`Placeholders.kt`): the layout of the real row (the same padding and heights), faint shapes, and no text.

`FastScrollbar` (`ui/common/FastScrollbar.kt`, one composable for `LazyListState` and `LazyGridState`) goes in a `Box` over the list:

- The thumb shows while the list scrolls, and it fades out after 1.5 s without a scroll (`defaultEffectsSpec`). It leaves the composition when it is hidden, so it takes no touch and has no semantics at rest.
- The thumb length is the share of the visible items with a minimum of 48 dp. The position and the target of a drag are numbers of items (`FastScrollMath`), from the total number of items, not from the rows that are loaded.
  A drag calls `scrollToItem` (no animation). The finger is measured in the coordinates of the window, because the thumb moves while the list scrolls.
- The touch target is 48 dp wide and as long as the thumb. The node takes touches only inside its bounds, so it never covers a button of a row. The visual part is a thin rounded bar. While the finger holds it, it grows to 12 dp and the corner changes
  (`fastSpatialSpec`), and the colour changes to `primary` (`fastEffectsSpec`). There is no square highlight (section 9.1).
- The bubble (`primaryContainer`, `onPrimaryContainer`, 64 dp, large letter) shows left of the thumb at the height of the thumb while it is dragged (scale and fade with `fastSpatialSpec` and `fastEffectsSpec`). It shows the letter of the first item that shows.
  A list with no sections has no bubble.
- The padding of the track is the bottom inset of the lists (the bar and the pill) and the end inset of the system bars. A detail screen adds the status bar at the top (`detailScrollPadding`).
- TalkBack: the thumb has the description "Scroll position", a range from 0 to 1 and the action `setProgress` (a scroll by position), and the state description with the letter.

Where it is used: Artists, Albums (grid, `LazyGridState`), the album lists of Home (`AlbumKindScreen`: the same grid, in memory, no letters and no bubble), Songs, Genres, Playlists, the playlist detail and the album detail with more than 30 rows, and the albums of an artist with more than 30 albums.
Version 1 has NO thumb on: Favourites (three lists in one column: a thumb needs one count and one index), the Queue (the remove button and the drag handle sit at the right edge, where the thumb would be),
the search results (at most 30 rows of each kind).
The album detail reads the whole album in one page (1000 rows), because the disc headers need all songs.

Checks: `ListLayoutTest`, `FastScrollMathTest`, and `PagedListTest` (JVM); `FastScrollbarTest` and the step `theFastScrollerPasses` of `AccessibilityTest` (emulator); the Rust tests of `sections` in the store and android crates.

## 10. Build and run (only on the remote builder)

Never build on the laptop. Use `/home/nova/flutterplay-build-lxc/remote-build-cat.sh` (see its header):

```sh
/home/nova/flutterplay-build-lxc/remote-build-cat.sh sync
/home/nova/flutterplay-build-lxc/remote-build-cat.sh run 'cd android && ./gradlew --no-daemon assembleDebug'
/home/nova/flutterplay-build-lxc/remote-build-cat.sh fetch android/app/build/outputs/apk/debug/app-debug.apk
```

- `fetch` copies the file to `/home/nova/flutterplay-build-lxc/fetched/`. Then run `adb install -r` on the laptop (see MOBILE_TESTING.md).
- Each remote command shall finish within about 9 minutes. For a longer job, start a `nohup` job and poll it.
- The builder container needs: JDK 17 or newer, the Android SDK (platform `android-37.x`, build tools 37.0.0, NDK `30.0.16248370`),
  `cargo-ndk` 4.1.2, and a persistent `GRADLE_USER_HOME` (for example `/work/.gradle`). Milestone 0 checks and installs them.
  Set `ANDROID_HOME`, `ANDROID_NDK_HOME`, and `GRADLE_USER_HOME` in the command with `-e` or in the `run` string.
- Use the Gradle wrapper with Gradle 9.9.2 (`gradle-wrapper.properties`). AGP 9.5.2 needs Gradle 9.6.0 or newer.
- Signing: the APK for sideload needs a signature. Debug builds use the standard debug key. Release builds use a local key
  that is not in the repository (decided at A8):
  - The keystore is a PKCS12 file outside the repository. On the builder it is `/work/.android/flutterplay-release/release.p12`
    (mode 700 for the folder, 600 for the file; `/work` is the bind mount, so it persists; `rsync --delete` of `sync` touches only `/work/flutterplay`).
    Keep a copy of the file and of the passwords in a safe place: an update of an installed app needs the same key.
  - Gradle reads four values from `$GRADLE_USER_HOME/gradle.properties` (on the builder `/work/.gradle/gradle.properties`, mode 600; on a laptop
    `~/.gradle/gradle.properties`) or from environment variables of the same names: `FLUTTERPLAY_KEYSTORE` (path of the file),
    `FLUTTERPLAY_KEYSTORE_PASSWORD`, `FLUTTERPLAY_KEY_ALIAS`, and `FLUTTERPLAY_KEY_PASSWORD`. The key alias is `flutterplay-release`.
  - Create the keystore once. Put the password in a file with mode 600 and give the file to `keytool`, so that no password is on a command line:
    `keytool -genkeypair -keystore release.p12 -storetype PKCS12 -alias flutterplay-release -keyalg RSA -keysize 4096 -validity 10000
    -dname "CN=flutterplay release, O=flutterplay" -storepass:file pw.tmp -keypass:file pw.tmp`. Write the four lines into `gradle.properties`, then delete `pw.tmp`.
  - `app/build.gradle.kts` makes the `release` signing config only when all four values exist. The task `checkReleaseSigning` runs before
    `preReleaseBuild`. It stops a release build with a clear message when a value or the keystore file is missing. A debug build does not depend
    on it, because AGP would otherwise make an unsigned release APK without an error.
  - Build and check the release APK:
    ```sh
    /home/nova/flutterplay-build-lxc/remote-build-cat.sh run 'nohup /work/gw.sh release assembleRelease > /dev/null 2>&1 &'
    /home/nova/flutterplay-build-lxc/remote-build-cat.sh run 'tail -3 /work/logs/release.log'
    /home/nova/flutterplay-build-lxc/remote-build-cat.sh run '/work/Android/Sdk/build-tools/37.0.0/apksigner verify --print-certs android/app/build/outputs/apk/release/app-release.apk'
    /home/nova/flutterplay-build-lxc/remote-build-cat.sh fetch android/app/build/outputs/apk/release/app-release.apk
    ```
    (`/work/gw.sh` is the helper on the builder. It sets `ANDROID_HOME`, `ANDROID_NDK_HOME`, and `GRADLE_USER_HOME`, and writes `/work/logs/<name>.log`.)
- Release shrinking (R8): see section 5.3 and the file `android/app/proguard-rules.pro`.

### App icon

- The source is `android/icon-source/flutterplay-icon.svg` (a circle with a radial gradient, a faint ellipse, and the butterfly in two paths).
  The other design files stay outside the repository.
- Run `tools/mobile/make-icon-resources.py` after you change the SVG. It writes `drawable/ic_launcher_background.xml`,
  `drawable/ic_launcher_foreground.xml`, `drawable/ic_notification.xml`, and `mipmap-anydpi/ic_launcher.xml`. Do not edit these files by hand.
- The layers are 108 dp. The circle of the SVG is the 72 dp area that the launcher mask shows. The butterfly is inside the 66 dp safe zone.
  The background has a solid base so that the area outside the circle is never transparent.
- The monochrome layer for themed icons is the foreground drawable (the system reads only its alpha).
  `minSdk` 36 needs no bitmap fallback and no `roundIcon` (Android developer documentation, "Adaptive icons").
- The small icon of the media notification is `ic_notification` (the butterfly, white, 24 dp).

## 11. Target devices and GrapheneOS

- Devices: Pixel 10 Pro and Pixel 6 Pro. Both have an arm64 CPU. Both run GrapheneOS. Check the Android version of each with
  `adb shell getprop ro.build.version.sdk`. `minSdk` 36 needs Android 16 or newer.
- GrapheneOS has no Google Play services. Rules for the dependencies:
  - Do not add `play-services-*`, Firebase, `media3-datasource-cronet`, or the Google Cast framework.
  - The POM files of `media3-exoplayer`, `media3-session`, `media3-common`, `media3-datasource`, and `media3-datasource-okhttp` 1.11.1 contain no Google Play services dependency.
    The POM files of `coil-compose` and `coil-network-okhttp` 3.6.3 list OkHttp and Kotlin only.
  - Test at milestone A1 and milestone A6 on a GrapheneOS device. Check the `dependencies` output for any `com.google.android.gms` entry.
  - Checked at A4 (`./gradlew :app:dependencies --configuration releaseRuntimeClasspath`, with Coil and Navigation 3): no `com.google.android.gms`, no `play-services`, no `firebase` entry.
- Wireless debugging works as on AOSP (MOBILE_TESTING.md). This was not tested on GrapheneOS.

## 12. Milestones for the implementation

Do the milestones in this order. Each milestone is small. Each has a done test.
Commit after each milestone (the main chat commits).

| Id | Task | Done when |
|---|---|---|
| A0 | Builder check. Install or check JDK 17 or newer, the Android SDK, NDK r30, `cargo-ndk` 4.1.2, and the Gradle cache on the builder. Create the empty `android/` Gradle project with the versions of section 2 | `./gradlew --no-daemon assembleDebug` builds an APK on the builder. `tools/mobile/check-mobile-env.sh` passes on the laptop |
| A1 | Skeleton with a Hello screen that calls the Rust core. Create the crates `flutterplay-android` and `uniffi-bindgen`. Add the `buildRust` task. Show the core version string in a Compose screen | The APK installs on the emulator `araeplay-api37` and on a Pixel. The screen shows the version from Rust. `cargo test` of the workspace stays green |
| A2 | Theme and navigation shell. `MaterialExpressiveTheme`, the three colour sources, light, dark, pure black, the bottom bar of 56 dp, the More menu, the empty screens, the pill placeholder. Add the feature that switches off the `cxx` bridge of `flutterplay_theme` | Unit test of the contrast rule (4.5:1 for `primary` on `on-primary` and all text pairs) passes for all schemes. Screenshots match `docs/android/images/` in layout |
| A3 | Sign in. The sign-in screen, the plain-HTTP card, the per-URL confirmation, `KeystoreSecretStore`, the local network permission flow, the core login call | Sign in works against `flutterplay-fakeserver` on the emulator (MOBILE_TESTING.md, "Fake server bridge"). No password in the files of the app (check with `adb shell run-as`) |
| A4 | Library browsing. Home with tiles and rows, Library, the list screens, the detail screens, Search | Instrumented tests list and scroll the fake server data. Paging works for 1000 items |
| A5 | Player and queue. `ExoAudioPlayer`, the pill, the full-screen player, the expanded queue, the overflow sheet, the Queue screen, favourite and rating | An instrumented test plays a fake server stream. The play key and the pill keys change state. The queue edits reach the core |
| A6 | Service and session. `PlaybackService`, the media notification, the Stop command, audio focus, continue after swipe-away | Manual check on a Pixel: playback continues with the screen off and after the swipe-away. The notification and the Stop command stop playback |
| A7 (done) | Settings. All screens of ANDROID_DESIGN.md section 7.11, DataStore, the live Home grid, the bottom bar editor, playback quality, cache | Changes in Settings show at once in Home and in the bar. Settings survive a restart |
| A8 | Polish. TalkBack labels, touch targets of 48 dp, back handling, edge-to-edge, dark mode check against `images/dark/`, release signing, R8 rules | The check list in ANDROID_DESIGN.md section 10 is done. A release APK installs and runs on both Pixels |

## 13. Testing on a device

Read [MOBILE_TESTING.md](../../MOBILE_TESTING.md). It covers the environment check, the core boundary check,
the headless emulator, the fake server bridge, and wireless debugging on a Pixel.

## 14. Open points

- Resolved at A3: the cleartext rule with OkHttp and the Rust sockets (section 7.2), the local network rule for a private address and loopback (section 7.1),
  and the TLS verifier on Android (section 7.4).
- Resolved after A3: a redirect from a confirmed `http` address to another unconfirmed `http` origin in the reqwest transport (section 7.2).
- Open after A3: the other address ranges and `.local` names for the local network permission need a test on a device with such a network.
- Open after A3: an https login that succeeds needs a server with a trusted certificate (the fake server has no TLS option).
- Resolved at A7: Settings, Server has the button "Sign out" (`forget_server`: the profile, the password, and the core cache go) and the button "Remove confirmation" (the new core command `RevokePlainHttp`: it clears the confirmation of the saved profile and goes back to the sign-in form, which asks again).
- Resolved at A4 for Coil: Coil 3.6.3 (built with OkHttp 4.12.0) works with OkHttp 5.5.1 (`CoverLoadingTest` on the emulator: the cover loads through the shared client, the memory and disk caches hit with the explicit keys, and an unconfirmed `http` origin fails in the interceptor). Gradle resolves `okhttp:4.12.0 -> 5.5.1`. Resolved at A5 for Media3: `media3-datasource-okhttp` 1.11.1 (built with OkHttp 4.12.0) plays the streams of the fake server through OkHttp 5.5.1 (`PlaybackTest` on the emulator: the stream loads through the shared client with the plain-HTTP interceptor, and the position moves).
- Found at A4: a network interceptor runs after the connection opened. A request to an unconfirmed address that cannot be reached fails with a connect error first. The rule still holds, because no request is sent.
- Not in A4 (the core or the milestone has no support): the artist "Top songs" (the core has no call for top songs). The playlist writes came with the playlist milestone and the playback actions with A5.
- Resolved at A6: the list of active apps (section 6.2). Not tested at A6: a real Pixel and GrapheneOS, Bluetooth media buttons, and the 10 minute timeout of the foreground state.
- Resolved at A5: the output device name and the output switcher (section 6.3).
- Open after A5: the format chip has no bit depth (neither `Song` nor `StreamInfo` has it), and the chip for a transcoded stream has no data (the app sets no maximum bit rate before A7). The queue screen has no "Playing from" source (the core keeps no source of the queue). Drag in the queue with the shuffle on moves the entry in the list order, not in the play order. Audio focus and headphones: see section 6.2.
- Open after A5: the song lists of Search and Favourites play only the tapped song (the screens hold rows, not the whole list).
- Done at A8 (details in A8_CHECKLIST.md): TalkBack names, roles, and states; the 48 dp rule (tested with the Accessibility Test Framework and with the touch bounds of Compose);
  back handling with predictive back (`enableOnBackInvokedCallback`, `PredictiveBackHandler` for the player layer); release signing; R8 with keep rules; no `com.google.android.gms`
  in `releaseRuntimeClasspath`. The tests: `AccessibilityTest`, `AccessibilityValidatorTest`, `BackHandlingTest`, and the script `tools/mobile/check-release.sh`.
- Decided after A8: the "Transcode format" row of Playback (Server default, MP3, Opus) is built (section 9, "Playback quality").
- Open after A8: the dark `primary-container` and the `primary` colours are brighter than in the images of `images/dark/` and `images/`. The mockup uses an HSL formula, and the app uses
  the Material 3 tonal palette of the shared Rust crate `flutterplay-theme`. A change in that crate also changes the desktop app, so it needs a decision (A8_CHECKLIST.md, section 4).
- Open after A8: the Queue screen has no "Playing from" line (the core keeps no source of the queue; open since A5).
- Done at the fast scroller (section 9.3): `sections` of the core, random-access `PagedList`, `FastScrollbar`. Open: no thumb on Favourites, the Queue, and the search results (reasons in section 9.3);
  the pages that were loaded stay in memory until the list closes (3000 rows are small; a library of 100000 rows needs an eviction).
- Open after A8: the colours of the album-art and wallpaper sources were not compared with the images (the fake server gives one flat cover and the emulator has another wallpaper).
  The release APK was not run on the Pixels (none reachable): the steps are in MOBILE_TESTING.md.
- Resolved at A2: `ShortNavigationBar` cannot have 56 dp or a wide active tab (see section 3). The app has a custom bar.
- Resolved at A2: the icons are vector files (section 2). Navigation 3 is the navigation (section 9).
- Resolved at A2: the seed colour and the album art colour use the Rust function `material_from_source` and `material_from_image` (section 4). The cxx bridge of `flutterplay_theme` is a cargo feature.
- A later `SplitButton` in Compose Material3: check after each update.
- Done at the playlist milestone: rename, delete (with a confirmation), remove a song, reorder by drag, public or private, create from the Playlists list, add to a playlist with a message,
  and playlists of other users as read only lists. Messages for failed writes: `PlaylistFailed`, `MarkFailed`, and `Notice` reach the UI (section 5.1). Tests: `notices.rs` and the playlist test of `handle.rs`
  (fake server, Rust), `ReorderMathTest` and `PagedListTest` (JVM), `PlaylistEditTest` (emulator).
- Open after the playlist milestone: a failed `PlaylistMove` leaves the new order in the cache while the server has the old one (the core rule of the desktop). The message says the server did not accept the change,
  and the order of the server returns when the app reads the playlist from the server again. The drag does not scroll the list by itself when a row reaches the edge of the screen (same as the Queue screen). "Add to playlist" exists for songs only,
  not for a whole album or playlist.
