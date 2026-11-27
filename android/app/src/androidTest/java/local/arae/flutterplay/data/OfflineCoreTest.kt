// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.SongOfflineState
import local.arae.flutterplay.core.StopReasonView
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The offline calls of the core on a device (OFFLINE_DESIGN.md, section 12): pin an album, read the rows and the states, the free space of the
 * disk (`statvfs` on Android), the offline cover, the lists with `playable_only`, and the end of a pin. The test uses the core of the app.
 * It needs the server of the playback tests (`--artists 100 --albums 10 --songs 3 --stream-seconds 30`) and the argument `-e serverUrl`.
 */
@RunWith(AndroidJUnit4::class)
class OfflineCoreTest {
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.signInAndSync()
        // The emulator has a mobile network, which is metered. The rule "Download only on Wi-Fi" would hold the downloads.
        runBlocking { FakeServerSession.app.settings.update { it.copy(downloadWifiOnly = false) }.join() }
        // The app sends the folder at each start. The folder is the default folder of the core: `filesDir/core/offline`.
        core.library.setOfflineSettings("", "original", true)
    }

    @After
    fun tearDown() {
        if (FakeServerSession.serverUrl != null) FakeServerSession.forget()
    }

    @Test
    fun theFreeSpaceOfTheDiskIsKnown() = runBlocking {
        val free = core.library.offlineFreeBytes()
        assertTrue("The core cannot read the free space: $free", free > 0)
    }

    @Test
    fun aPinnedAlbumDownloadsAndTheStateReachesTheCalls() = runBlocking {
        val album = core.library.albums(ListFilter(), 0, 1).rows.first()
        val songCount = core.library.songs(ListFilter(albumId = album.id), 0, 50).rows.size
        assertTrue(songCount > 0)
        assertTrue(core.library.pins().isEmpty())

        core.library.pin(PinKindView.ALBUM, album.id)
        withTimeout(TIMEOUT_MS) {
            while (core.library.pins().firstOrNull()?.playableCount != songCount) delay(POLL_MS)
        }
        val pin = core.library.pins().single()
        assertEquals(PinKindView.ALBUM, pin.kind)
        assertEquals(album.id, pin.id)
        assertEquals(album.name, pin.name)
        assertEquals(songCount, pin.songCount)
        assertTrue(pin.bytes > 0)

        val ids = core.library.songs(ListFilter(albumId = album.id), 0, 50).rows.map { it.id }
        val states = core.library.songStates(ids + "a-song-that-no-pin-needs")
        assertEquals(songCount, states.size)
        assertTrue(states.all { it.state == SongOfflineState.READY })

        val downloads = withTimeout(TIMEOUT_MS) { core.downloads.first { it != null && it.ready == songCount && it.pendingBytes == 0L } }!!
        assertEquals(StopReasonView.NONE, downloads.stopReason)
        assertTrue(downloads.readyBytes > 0)

        // The files are in the folder of the app, below `filesDir/core/offline`.
        val offline = File(FakeServerSession.filesDir(), "core/offline")
        assertTrue(offline.walkTopDown().count { it.isFile && it.extension != "part" && it.length() > 0 } >= songCount)

        withTimeout(TIMEOUT_MS) {
            while (core.library.coverOfflineFile(album.coverArtId)?.let { File(it).isFile } != true) delay(POLL_MS)
        }

        val playable = core.library.albums(ListFilter(playableOnly = true), 0, 50)
        assertEquals(1, playable.total)
        assertEquals(album.id, playable.rows.single().id)
        assertEquals(songCount, core.library.songs(ListFilter(playableOnly = true), 0, 50).total)

        core.library.unpin(PinKindView.ALBUM, album.id)
        withTimeout(TIMEOUT_MS) {
            while (core.library.pins().isNotEmpty()) delay(POLL_MS)
        }
        assertEquals(0, core.library.albums(ListFilter(playableOnly = true), 0, 50).total)
    }

    private companion object {
        const val TIMEOUT_MS = 120_000L
        const val POLL_MS = 250L
    }
}
