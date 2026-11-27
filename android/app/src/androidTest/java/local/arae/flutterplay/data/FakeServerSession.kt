// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.core.SleepModeView
import local.arae.flutterplay.data.AppSettings
import org.json.JSONArray
import org.json.JSONObject
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/**
 * A session of the app core on `flutterplay-fakeserver` (MOBILE_TESTING.md, "Fake server bridge"). The tests that browse the library
 * use the core of the application, as the screens do. Pass the address with `-e serverUrl http://127.0.0.1:<port>`.
 * The server of these tests has 100 artists, 1000 albums, and 3000 songs (`--artists 100 --albums 10 --songs 3`).
 */
object FakeServerSession {
    const val ARTISTS = 100
    const val ALBUMS = 1000
    const val SONGS = 3000

    private const val TIMEOUT_MS = 120_000L
    private const val USER = "ann"
    private const val PASSWORD = "correct horse"

    val serverUrl: String? get() = InstrumentationRegistry.getArguments().getString("serverUrl")

    val app: FlutterplayApplication
        get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication

    val core: CoreSession
        get() = app.core

    /** The folder `filesDir` of the app. The core keeps its data below it. */
    fun filesDir(): java.io.File = InstrumentationRegistry.getInstrumentation().targetContext.filesDir

    /** Set the state of the fake server with its control path. [json] is an object with the fields that change. */
    fun control(json: String) {
        val request = Request.Builder()
            .url("$serverUrl/__control/state")
            .post(json.toRequestBody("application/json".toMediaType()))
            .build()
        OkHttpClient().newCall(request).execute().use { check(it.isSuccessful) { "The control path answered ${it.code}" } }
    }

    /**
     * Put the state of the fake server back to the state of a new server. The control path only sets the fields that a body names, and
     * no path resets all of them, so this function names every field that a test can change (the fields of `fakenavidrome.h`).
     * A test that left play history, marks, a play queue, or a playlist on the server would change the next test: Home shows the
     * lists "recent" and "frequent" from the server, and the sync reads the marks.
     */
    fun resetServer() {
        control(
            """
            {"offline":false,"failingEndpoint":"","nativeEnabled":true,"nativeDropsLastSong":false,"indexBasedQueue":true,
             "transcodeOffset":true,"emptyStarred":false,"recentAlbumIds":[],"frequentAlbumIds":[],"similarSongsAvailable":false,
             "artistInfoAvailable":true,"songLyricsExtension":true,"removedSongs":[],"latencyMs":0,"missingSongs":0,
             "maxAlbumPageSize":500,"starredIds":[],"ratings":{},
             "playQueue":{"ids":[],"current":0,"position":0,"changed":"","changedBy":""},
             "serveSongFiles":false,"rangeSupported":true,"songFileBytes":0,"fileBytesPerSecond":0,
             "clearScrobbles":true,"clearStreamCalls":true,"clearAnnotationCalls":true,"clearPlayCounts":true}
            """.trimIndent(),
        )
        // The playlists: a new server has "p1" and "p2" only.
        val state = JSONObject(stateText())
        val playlists = state.getJSONArray("playlists")
        for (index in 0 until playlists.length()) {
            val id = playlists.getJSONObject(index).getString("id")
            if (id != "p1" && id != "p2") post("remove-playlist", """{"id":"$id"}""")
        }
        post("lyrics", """{"clear":true}""")
        post("playlist", """{"id":"p1","name":"Favourites mix","owner":"$USER","isPublic":false,"songIds":["s0-0-1","s0-0-0"]}""")
        post("playlist", """{"id":"p2","name":"Empty","owner":"$USER","isPublic":true,"songIds":[]}""")
    }

    /** A playlist of the fake server. */
    data class ServerPlaylist(val id: String, val name: String, val owner: String, val isPublic: Boolean, val songIds: List<String>)

    /** Add or replace a playlist on the fake server. The core sees it at the next sync, so call this before [signInAndSync]. */
    fun setPlaylist(playlist: ServerPlaylist) = post(
        "playlist",
        JSONObject()
            .put("id", playlist.id)
            .put("name", playlist.name)
            .put("owner", playlist.owner)
            .put("isPublic", playlist.isPublic)
            .put("songIds", JSONArray(playlist.songIds))
            .toString(),
    )

    /**
     * Give a song of the fake server lyrics. [lines] are the start in ms and the text of each line. A line of unsynced lyrics has no start,
     * so its start is ignored. The lyrics stay until the next [resetServer].
     */
    fun setLyrics(songId: String, synced: Boolean, lines: List<Pair<Long, String>>) = post(
        "lyrics",
        JSONObject()
            .put("songId", songId)
            .put("synced", synced)
            .put(
                "lines",
                JSONArray(lines.map { (start, text) -> JSONObject().put("startMs", start).put("text", text) }),
            )
            .toString(),
    )

    /** Remove a playlist from the fake server. The core keeps it in its cache until the next sync. */
    fun removePlaylist(id: String) = post("remove-playlist", """{"id":"$id"}""")

    /** The playlists that the fake server holds now. */
    fun serverPlaylists(): List<ServerPlaylist> {
        val playlists = JSONObject(stateText()).getJSONArray("playlists")
        return List(playlists.length()) {
            val playlist = playlists.getJSONObject(it)
            val songs = playlist.getJSONArray("songIds")
            ServerPlaylist(
                id = playlist.getString("id"),
                name = playlist.getString("name"),
                owner = playlist.getString("owner"),
                isPublic = playlist.getBoolean("isPublic"),
                songIds = List(songs.length()) { index -> songs.getString(index) },
            )
        }
    }

    /** Make the fake server refuse one endpoint of the Subsonic API (for example `updatePlaylist`). An empty name ends it. */
    fun failEndpoint(endpoint: String) = control(JSONObject().put("failingEndpoint", endpoint).toString())

    /** A "stream" request of the fake server. [format] is empty for a request without a format. [maxBitRate] is 0 for a request without a limit. [range] is the header "Range" ("" without one). [status] is the HTTP status of the answer. */
    data class StreamCall(val songId: String, val format: String, val maxBitRate: Int, val range: String = "", val status: Int = 0)

    /** The "stream" requests of the fake server, in order. */
    fun streamCalls(): List<StreamCall> {
        val calls = JSONObject(stateText()).getJSONArray("streamCalls")
        return List(calls.length()) {
            val call = calls.getJSONObject(it)
            StreamCall(call.getString("songId"), call.getString("format"), call.getInt("maxBitRate"), call.optString("range"), call.optInt("status"))
        }
    }

    /** A scrobble or a "now playing" call of the fake server. [playedAtMs] is the time of the start of the song. [submission] is false for "now playing". */
    data class ServerScrobble(val songId: String, val playedAtMs: Long, val submission: Boolean)

    /** The calls of "scrobble" that the fake server got, in order. */
    fun serverScrobbles(): List<ServerScrobble> {
        val calls = JSONObject(stateText()).getJSONArray("scrobbles")
        return List(calls.length()) {
            val call = calls.getJSONObject(it)
            ServerScrobble(call.getString("songId"), call.getLong("playedAtMs"), call.getBoolean("submission"))
        }
    }

    /** The calls of "star", "unstar", and "setRating" that the fake server got, as text in order. */
    fun annotationCalls(): List<String> {
        val calls = JSONObject(stateText()).getJSONArray("annotationCalls")
        return List(calls.length()) { calls.getString(it) }
    }

    /** The formats that the "stream" requests asked for, in order. */
    fun streamFormats(): List<String> = streamCalls().map { it.format }

    private fun stateText(): String {
        val request = Request.Builder().url("$serverUrl/__control/state").build()
        return OkHttpClient().newCall(request).execute().use { response ->
            check(response.isSuccessful) { "The control path answered ${response.code}" }
            response.body.string()
        }
    }

    private fun post(endpoint: String, json: String) {
        val request = Request.Builder()
            .url("$serverUrl/__control/$endpoint")
            .post(json.toRequestBody("application/json".toMediaType()))
            .build()
        OkHttpClient().newCall(request).execute().use { check(it.isSuccessful) { "The control path $endpoint answered ${it.code}" } }
    }

    /** Write the default settings. The tests that read Home or the bottom bar start from the defaults, as a new install does. */
    fun resetSettings() = runBlocking {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication
        app.settings.update { AppSettings() }.join()
    }

    /**
     * Put the player modes back to the values of a new install. The core keeps them for the whole process, so a test that changes one
     * of them would change the next test (the shuffle mode changes which song the key "Next" plays).
     */
    fun resetPlayerModes() = runBlocking {
        val core = core
        core.library.setShuffle(false)
        core.library.setRepeat(RepeatView.OFF)
        core.library.setSpeed(1.0)
        core.library.startSleepTimer(SleepModeView.OFF, 0)
        core.library.setStopAfterCurrent(false)
        // The modes that the app keeps (shuffle style, repeat count, similar songs, pitch) come from the settings. `resetSettings` wrote
        // the defaults, and the application sends them to the core.
        // The core answers in order. A player state that is not there yet has the default modes.
        withTimeout(TIMEOUT_MS) {
            core.player.first {
                it == null || (
                    !it.shuffle && it.repeat == RepeatView.OFF && it.shuffleStyle == ShuffleStyleView.RANDOM && it.repeatCount == 1 &&
                        !it.stopAfterCurrent && !it.autoContinue && it.pitchCorrection
                    )
            }
        }
    }

    /**
     * Forget the saved server, sign in again, and wait until the core has the whole library of the fake server.
     * The server, the settings, and the player modes start from the defaults. [serverState] is a body for the control path
     * that the test needs after the reset (for example `{"starredIds":["s0-0-0"]}`). [playlists] are put on the server after the reset,
     * so the first sync reads them.
     */
    fun signInAndSync(serverState: String? = null, playlists: List<ServerPlaylist> = emptyList()) = runBlocking {
        val core = core
        resetServer()
        // The state that the test needs comes after the reset.
        serverState?.let { control(it) }
        playlists.forEach(::setPlaylist)
        resetSettings()
        resetPlayerModes()
        core.forgetServer()
        withTimeout(TIMEOUT_MS) { core.session.first { it?.phase == PhaseView.NO_SERVER } }
        core.signIn(checkNotNull(serverUrl), USER, PASSWORD, plainHttpConfirmed = true)
        withTimeout(TIMEOUT_MS) { core.session.first { it?.phase == PhaseView.READY } }
        // A test that left the offline mode on would start the next test offline. The core takes the command with a server.
        core.library.setOfflineMode(false)
        withTimeout(TIMEOUT_MS) { core.offline.first { it.kind == OfflineKindView.ONLINE } }
        withTimeout(TIMEOUT_MS) {
            while (songTotal(core) < SONGS || albumTotal(core) < ALBUMS) delay(POLL_MS)
        }
    }

    fun forget() {
        core.forgetServer()
    }

    private suspend fun albumTotal(core: CoreSession) =
        runCatching { core.library.albums(ListFilter(), 0, 1).total }.getOrDefault(0)

    private suspend fun songTotal(core: CoreSession) =
        runCatching { core.library.songs(ListFilter(), 0, 1).total }.getOrDefault(0)

    private const val POLL_MS = 250L
}
