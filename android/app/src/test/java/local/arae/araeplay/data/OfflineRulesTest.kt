// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import local.arae.araeplay.core.ActiveFileView
import local.arae.araeplay.core.DownloadsView
import local.arae.araeplay.core.OfflineKindView
import local.arae.araeplay.core.SongOfflineState
import local.arae.araeplay.core.PinKindView
import local.arae.araeplay.core.PinRow
import local.arae.araeplay.core.StopReasonView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OfflineRulesTest {
    private fun downloads(
        queued: Int = 0,
        downloading: Int = 0,
        ready: Int = 0,
        failed: Int = 0,
        stop: StopReasonView = StopReasonView.NONE,
    ) = DownloadsView(
        queued = queued, downloading = downloading, ready = ready, failed = failed, waitingForRetry = 0,
        readyBytes = 0, pendingBytes = 0, activeBytesDone = 0, active = emptyList(), stopReason = stop, paused = false, revision = 0,
    )

    private fun pin(songs: Int = 4, playable: Int = 0, pending: Int = 0, failed: Int = 0) = PinRow(
        kind = PinKindView.ALBUM, id = "a1", name = "Blue", coverArtId = "", songCount = songs, playableCount = playable,
        pendingCount = pending, failedCount = failed, missingCount = 0, bytes = 0,
    )

    @Test
    fun theStateOfAnItemFollowsItsPinAndTheDownloads() {
        assertEquals(PinState.None, pinState(null, downloads()))
        assertEquals(PinState.Downloading, pinState(pin(pending = 3), downloads(queued = 3)))
        assertEquals(PinState.Downloading, pinState(pin(pending = 3), null))
        assertEquals(PinState.WaitingForWifi, pinState(pin(pending = 3), downloads(queued = 3, stop = StopReasonView.METERED)))
        assertEquals(PinState.Waiting, pinState(pin(pending = 3), downloads(queued = 3, stop = StopReasonView.USER_PAUSED)))
        assertEquals(PinState.Failed, pinState(pin(playable = 3, failed = 1), downloads(failed = 1)))
        assertEquals(PinState.Ready, pinState(pin(playable = 4), downloads(ready = 4)))
        // A song that waits counts before a song that failed.
        assertEquals(PinState.Downloading, pinState(pin(pending = 1, failed = 1), downloads(queued = 1, failed = 1)))
    }

    @Test
    fun theMarkOfAPinHasTheProgressOnlyWhileItLoads() {
        assertEquals(null, pinMark(null, downloads()))
        assertEquals(OfflineMark(PinState.Downloading, 0.25f), pinMark(pin(songs = 4, playable = 1, pending = 3), downloads(queued = 3)))
        assertEquals(OfflineMark(PinState.Ready), pinMark(pin(playable = 4), downloads(ready = 4)))
        assertEquals(OfflineMark(PinState.WaitingForWifi), pinMark(pin(pending = 3), downloads(queued = 3, stop = StopReasonView.METERED)))
    }

    @Test
    fun theMarkOfASongFollowsItsStateAndItsOwnBytes() {
        val loading = downloads(downloading = 1).copy(active = listOf(ActiveFileView(songId = "s1", bytesDone = 25, bytesTotal = 100)))
        assertEquals(null, songMark(null, "s1", loading))
        assertEquals(OfflineMark(PinState.Ready), songMark(SongOfflineState.READY, "s1", loading))
        assertEquals(OfflineMark(PinState.Failed), songMark(SongOfflineState.FAILED, "s1", loading))
        assertEquals(OfflineMark(PinState.Downloading, 0.25f), songMark(SongOfflineState.DOWNLOADING, "s1", loading))
        assertEquals(OfflineMark(PinState.Downloading, null), songMark(SongOfflineState.DOWNLOADING, "s2", loading))
        assertEquals(OfflineMark(PinState.Waiting), songMark(SongOfflineState.WAITING, "s1", downloads(queued = 1)))
        assertEquals(OfflineMark(PinState.WaitingForWifi), songMark(SongOfflineState.WAITING, "s1", downloads(queued = 1, stop = StopReasonView.METERED)))
    }

    @Test
    fun aNewPinNeedsTheServerButARemoveDoesNot() {
        assertFalse(pinDimmed(OfflineKindView.ONLINE, pinned = false))
        assertTrue(pinDimmed(OfflineKindView.MANUAL, pinned = false))
        assertTrue(pinDimmed(OfflineKindView.AUTOMATIC, pinned = false))
        assertFalse(pinDimmed(OfflineKindView.MANUAL, pinned = true))
    }

    @Test
    fun theFractionIsThePartOfTheSongsOnTheDevice() {
        assertEquals(0.5f, pin(songs = 4, playable = 2).fraction(), 0f)
        assertEquals(0f, pin(songs = 0).fraction(), 0f)
        assertEquals(1f, pin(songs = 2, playable = 3).fraction(), 0f)
    }

    @Test
    fun theNetworkRuleHoldsTheDownloadsOnlyOnAMeteredNetworkWithTheRuleOn() {
        assertFalse(downloadNetworkAllowed(wifiOnly = true, metered = true))
        assertTrue(downloadNetworkAllowed(wifiOnly = true, metered = false))
        assertTrue(downloadNetworkAllowed(wifiOnly = false, metered = true))
        assertTrue(downloadNetworkAllowed(wifiOnly = false, metered = false))
    }

    @Test
    fun theJobGoesOnWhileFilesWaitAndEndsWhenNoneWaitsOrAProblemStopsThem() {
        assertEquals(JobStep.Continue, jobStep(downloads(queued = 2)))
        assertEquals(JobStep.Continue, jobStep(downloads(downloading = 1)))
        assertEquals(JobStep.Finish, jobStep(downloads(ready = 5)))
        assertEquals(JobStep.Finish, jobStep(downloads(ready = 5, stop = StopReasonView.DISK_FULL)))
        assertEquals(JobStep.Problem(StopReasonView.DISK_FULL), jobStep(downloads(queued = 2, stop = StopReasonView.DISK_FULL)))
        assertEquals(JobStep.Problem(StopReasonView.WRITE_ERROR), jobStep(downloads(queued = 2, stop = StopReasonView.WRITE_ERROR)))
        assertEquals(JobStep.Problem(StopReasonView.NO_STORAGE), jobStep(downloads(queued = 2, stop = StopReasonView.NO_STORAGE)))
        assertEquals(JobStep.Finish, jobStep(downloads(queued = 2, stop = StopReasonView.NOT_ALLOWED)))
        // A pause and the network rule keep the job: the pause shows "Resume", and the constraint of the job holds the network rule.
        assertEquals(JobStep.Continue, jobStep(downloads(queued = 2, stop = StopReasonView.USER_PAUSED)))
        assertEquals(JobStep.Continue, jobStep(downloads(queued = 2, stop = StopReasonView.METERED)))
    }

    @Test
    fun theAppWantsAJobOnlyForFilesThatWaitAndAreNotHeldByAnOtherReason() {
        assertFalse(jobWanted(null))
        assertFalse(jobWanted(downloads(ready = 3)))
        assertTrue(jobWanted(downloads(queued = 1)))
        assertFalse(jobWanted(downloads(queued = 1, stop = StopReasonView.NOT_ALLOWED)))
    }

    @Test
    fun theProgressOfARunCountsOnlyTheFilesOfTheRun() {
        assertEquals(RunProgress(done = 0, total = 12), RunProgress.of(downloads(queued = 11, downloading = 1, ready = 400), readyAtStart = 400))
        assertEquals(RunProgress(done = 3, total = 12), RunProgress.of(downloads(queued = 8, downloading = 1, ready = 403), readyAtStart = 400))
        // A file that the user removed during the run does not give a negative count.
        assertEquals(RunProgress(done = 0, total = 2), RunProgress.of(downloads(queued = 2, ready = 399), readyAtStart = 400))
    }
}
