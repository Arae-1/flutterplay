// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.KeyStore
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.core.AppPaths
import local.arae.flutterplay.core.ForeignAudioPlayer
import local.arae.flutterplay.core.LoadSpec
import local.arae.flutterplay.core.NextTrackSpec
import local.arae.flutterplay.core.PlayerEventSink
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.core.ProblemKind
import local.arae.flutterplay.core.SessionView
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The sign in against `flutterplay-fakeserver` (MOBILE_TESTING.md, "Fake server bridge"). Pass the address of the server with
 * `-e serverUrl http://127.0.0.1:<port>`. The test is skipped without it. The account is `ann` with the password `correct horse`.
 * Each test has its own folders and its own Keystore key.
 */
@RunWith(AndroidJUnit4::class)
class SignInFlowTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val serverUrl: String? = InstrumentationRegistry.getArguments().getString("serverUrl")
    private val alias = "flutterplay.test.${UUID.randomUUID()}"
    private lateinit var root: File

    @Before
    fun setUp() {
        assumeNotNull(serverUrl)
        root = File(context.cacheDir, "flow-test-${UUID.randomUUID()}")
    }

    @After
    fun tearDown() {
        if (::root.isInitialized) root.deleteRecursively()
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(alias)
    }

    private fun start(): CoreSession {
        val paths = AppPaths(
            dataDir = File(root, "data").path,
            cacheDir = File(root, "cache").path,
            configDir = File(root, "config").path,
            downloadDir = File(root, "downloads").path,
        )
        return CoreSession(paths, KeystoreSecretStore(File(root, "secrets"), alias), SilentAudio())
    }

    private fun waitForSecret() {
        val deadline = System.nanoTime() + TIMEOUT_MS * 1_000_000L
        val folder = File(root, "secrets")
        while (folder.listFiles { file -> file.name.endsWith(".secret") }.isNullOrEmpty()) {
            if (System.nanoTime() > deadline) throw AssertionError("The core did not save the password in ${TIMEOUT_MS / 1000} s")
            Thread.sleep(50)
        }
    }

    private fun CoreSession.await(what: String, done: (SessionView) -> Boolean): SessionView = runBlocking {
        try {
            withTimeout(TIMEOUT_MS) { session.first { it != null && done(it) }!! }
        } catch (error: kotlinx.coroutines.TimeoutCancellationException) {
            throw AssertionError("Timeout while waiting for: $what; state: ${session.value}", error)
        }
    }

    @Test
    fun plainHttpWorksOnlyAfterTheConfirmation() {
        val core = start()
        core.await("the sign-in screen") { it.phase == PhaseView.NO_SERVER }

        core.signIn(serverUrl!!, "ann", "correct horse", plainHttpConfirmed = false)
        Thread.sleep(2_000)
        assertNotEquals(PhaseView.READY, core.session.value!!.phase)

        core.signIn(serverUrl, "ann", "correct horse", plainHttpConfirmed = true)
        val ready = core.await("the session") { it.phase == PhaseView.READY }
        assertTrue(ready.usesPlainHttp)
        assertEquals("ann", ready.userName)
        assertEquals(null, ready.problem)
    }

    @Test
    fun theRequestPolicyAllowsOnlyTheConfirmedAddress() {
        val core = start()
        core.await("the sign-in screen") { it.phase == PhaseView.NO_SERVER }
        val url = "http://127.0.0.1:1/".toHttpUrl()
        assertFalse(core.requestPolicy.allows(url))
        core.signIn(serverUrl!!, "ann", "correct horse", plainHttpConfirmed = true)
        core.await("the session") { it.phase == PhaseView.READY }
        assertTrue(core.requestPolicy.allows(serverUrl.toHttpUrl()))
        assertFalse(core.requestPolicy.allows(url))
    }

    @Test
    fun aWrongPasswordGivesTheKindWrongCredentials() {
        val core = start()
        core.await("the sign-in screen") { it.phase == PhaseView.NO_SERVER }
        core.signIn(serverUrl!!, "ann", "wrong", plainHttpConfirmed = true)
        val failed = core.await("the problem") { it.problem != null }
        assertEquals(ProblemKind.WRONG_CREDENTIALS, failed.problem!!.kind)
        assertEquals(PhaseView.NO_SERVER, failed.phase)
    }

    @Test
    fun aRestartOpensTheSavedSessionWithTheKeystorePassword() {
        val first = start()
        first.await("the sign-in screen") { it.phase == PhaseView.NO_SERVER }
        first.signIn(serverUrl!!, "ann", "correct horse", plainHttpConfirmed = true)
        first.await("the session") { it.phase == PhaseView.READY }
        // The core shows the session before it has saved the password: it writes the secret in a task of its own, and the Keystore
        // makes the key at the first write. A core that starts before the write has no password and asks for the sign-in again
        // (PASSWORD_NOT_AVAILABLE). The store writes the file in one step (`AtomicFile`), so a file that exists is complete.
        waitForSecret()

        val second = start()
        val ready = second.await("the saved session") { it.phase == PhaseView.READY }
        assertEquals("ann", ready.userName)
    }

    @Test
    fun noFileOfTheAppHoldsThePassword() {
        val core = start()
        core.await("the sign-in screen") { it.phase == PhaseView.NO_SERVER }
        core.signIn(serverUrl!!, "ann", "correct horse", plainHttpConfirmed = true)
        core.await("the session") { it.phase == PhaseView.READY }
        // Let the first sync write its files.
        Thread.sleep(2_000)
        val needles = listOf("correct horse", "correct%20horse", "correct+horse", "correct horse".toByteArray().joinToString("") { "%02x".format(it) })
        val files = root.walkTopDown().filter { it.isFile }.toList()
        assertTrue("The core shall have written files", files.isNotEmpty())
        for (file in files) {
            val text = String(file.readBytes(), Charsets.ISO_8859_1)
            for (needle in needles) assertFalse("${file.name} holds $needle", text.contains(needle))
        }
    }

    private companion object {
        const val TIMEOUT_MS = 30_000L
    }
}

/** A player that plays nothing: the sign-in tests need no audio. */
private class SilentAudio : ForeignAudioPlayer {
    override fun attach(events: PlayerEventSink) = Unit
    override fun load(request: LoadSpec) = Unit
    override fun setPaused(paused: Boolean) = Unit
    override fun seek(positionMs: ULong) = Unit
    override fun setSpeed(speed: Double) = Unit
    override fun setPitchCorrection(enabled: Boolean) = Unit
    override fun setVolume(volume: Float) = Unit
    override fun setGain(gainDb: Double) = Unit
    override fun setNext(next: NextTrackSpec?) = Unit
    override fun canSeekTo(positionMs: ULong) = false
}
