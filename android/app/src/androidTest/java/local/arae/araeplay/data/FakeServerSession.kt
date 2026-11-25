// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.araeplay.AraeplayApplication
import local.arae.araeplay.core.ListFilter
import local.arae.araeplay.core.PhaseView
import local.arae.araeplay.core.RepeatView
import local.arae.araeplay.core.SleepModeView
import local.arae.araeplay.data.AppSettings
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

/**
 * A session of the app core on `araeplay-fakeserver` (MOBILE_TESTING.md, "Fake server bridge"). The tests that browse the library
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

    val core: CoreSession
        get() = (InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as AraeplayApplication).core

    /** Set the state of the fake server with its control path. [json] is an object with the fields that change. */
    fun control(json: String) {
        val request = Request.Builder()
            .url("$serverUrl/__control/state")
            .post(json.toRequestBody("application/json".toMediaType()))
            .build()
        OkHttpClient().newCall(request).execute().use { check(it.isSuccessful) { "The control path answered ${it.code}" } }
    }

    /** Write the default settings. The tests that read Home or the bottom bar start from the defaults, as a new install does. */
    fun resetSettings() = runBlocking {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as AraeplayApplication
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
        // The core answers in order. A player state that is not there yet has the default modes.
        withTimeout(TIMEOUT_MS) { core.player.first { it == null || (!it.shuffle && it.repeat == RepeatView.OFF) } }
    }

    /**
     * Forget the saved server, sign in again, and wait until the core has the whole library of the fake server.
     * The settings and the player modes start from the defaults.
     */
    fun signInAndSync() = runBlocking {
        val core = core
        resetSettings()
        resetPlayerModes()
        core.forgetServer()
        withTimeout(TIMEOUT_MS) { core.session.first { it?.phase == PhaseView.NO_SERVER } }
        core.signIn(checkNotNull(serverUrl), USER, PASSWORD, plainHttpConfirmed = true)
        withTimeout(TIMEOUT_MS) { core.session.first { it?.phase == PhaseView.READY } }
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
