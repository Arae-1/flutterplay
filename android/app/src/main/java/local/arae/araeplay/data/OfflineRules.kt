// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import local.arae.araeplay.core.ActiveFileView
import local.arae.araeplay.core.DownloadsView
import local.arae.araeplay.core.OfflineKindView
import local.arae.araeplay.core.PinRow
import local.arae.araeplay.core.SongOfflineState
import local.arae.araeplay.core.StopReasonView

/** The state of a pinned item for the screens (OFFLINE_DESIGN.md, section 4.2). */
enum class PinState { None, Waiting, WaitingForWifi, Downloading, Ready, Failed }

/** A state for a state icon, with the progress of the download from 0 to 1, or `null` when the size is not known. */
data class OfflineMark(val state: PinState, val progress: Float? = null)

/**
 * The state of an item from its pin row and the state of the downloads. A pin with songs that wait is "Downloading" while the
 * downloader runs, "Waiting for Wi-Fi" while the network rule holds it, and "Waiting" while anything else holds it.
 * A pin with failed songs and no song that waits is "Failed".
 */
fun pinState(row: PinRow?, downloads: DownloadsView?): PinState = when {
    row == null -> PinState.None
    row.pendingCount > 0 -> waitingState(downloads)
    row.failedCount > 0 -> PinState.Failed
    else -> PinState.Ready
}

private fun waitingState(downloads: DownloadsView?): PinState = when (downloads?.stopReason) {
    null, StopReasonView.NONE -> PinState.Downloading
    StopReasonView.METERED -> PinState.WaitingForWifi
    else -> PinState.Waiting
}

/** The mark of the pin of an item, or `null` when the item has no pin. The album badge and the playlist row show it. */
fun pinMark(row: PinRow?, downloads: DownloadsView?): OfflineMark? {
    val state = pinState(row, downloads)
    return if (state == PinState.None) null else OfflineMark(state, row?.fraction()?.takeIf { state == PinState.Downloading })
}

/**
 * The mark of a song from the state that the core gives for it, or `null` when no pin needs the song.
 * A file in transfer shows the progress of its own bytes. A file that waits is "Waiting for Wi-Fi" while the network rule holds the downloads.
 */
fun songMark(song: SongOfflineState?, songId: String, downloads: DownloadsView?): OfflineMark? = when (song) {
    null -> null
    SongOfflineState.READY -> OfflineMark(PinState.Ready)
    SongOfflineState.FAILED -> OfflineMark(PinState.Failed)
    SongOfflineState.DOWNLOADING -> OfflineMark(PinState.Downloading, downloads?.active?.firstOrNull { it.songId == songId }?.progress())
    SongOfflineState.WAITING ->
        OfflineMark(if (downloads?.stopReason == StopReasonView.METERED) PinState.WaitingForWifi else PinState.Waiting)
}

private fun ActiveFileView.progress(): Float? = if (bytesTotal <= 0) null else (bytesDone.toFloat() / bytesTotal).coerceIn(0f, 1f)

/**
 * True when the control "Available offline" cannot work: offline mode needs no server to remove a pin, but a new pin needs it
 * (OFFLINE_DESIGN.md, section 4.1). The control stays active in the UI and shows the message when the user taps it.
 */
fun pinDimmed(offline: OfflineKindView, pinned: Boolean): Boolean = offline != OfflineKindView.ONLINE && !pinned

/** The part of the songs of a pin that are on the device, from 0 to 1. */
fun PinRow.fraction(): Float = if (songCount <= 0) 0f else (playableCount.toFloat() / songCount).coerceIn(0f, 1f)

/** The downloads use the network unless the rule "Download only on Wi-Fi" is on and the network is metered. */
fun downloadNetworkAllowed(wifiOnly: Boolean, metered: Boolean): Boolean = !(wifiOnly && metered)

/** The files that still wait for a download (OFFLINE_DESIGN.md, section 9.2). */
val DownloadsView.work: Int get() = queued + downloading + waitingForRetry

/** What the download job does with a new state of the downloads. */
sealed interface JobStep {
    /** The job goes on. */
    data object Continue : JobStep

    /** No file waits any more, or the downloads stopped for a reason that needs no message. The job ends. */
    data object Finish : JobStep

    /** The downloads stopped for a problem. The job ends, and the notification shows the problem. */
    data class Problem(val reason: StopReasonView) : JobStep
}

fun jobStep(downloads: DownloadsView): JobStep = when {
    downloads.work == 0 -> JobStep.Finish
    else -> when (val reason = downloads.stopReason) {
        StopReasonView.DISK_FULL, StopReasonView.WRITE_ERROR, StopReasonView.NO_STORAGE -> JobStep.Problem(reason)
        StopReasonView.NOT_ALLOWED, StopReasonView.NO_SERVER, StopReasonView.MOVING -> JobStep.Finish
        // A pause keeps the job and its notification, with the action "Resume". The network rule keeps the job too: the constraint of the job holds it.
        StopReasonView.USER_PAUSED, StopReasonView.METERED, StopReasonView.NONE -> JobStep.Continue
    }
}

/** True when the app shall have a download job: files wait, and nothing but a pause or the network rule holds the downloads. */
fun jobWanted(downloads: DownloadsView?): Boolean = downloads != null && jobStep(downloads) == JobStep.Continue

/**
 * The progress of one run of the job: how many files of this run are on the device, of how many. The files that were ready
 * before the run do not count, so "Downloading 3 of 12" is about the files that the user asked for.
 */
data class RunProgress(val done: Int, val total: Int) {
    companion object {
        fun of(downloads: DownloadsView, readyAtStart: Int): RunProgress {
            val done = (downloads.ready - readyAtStart).coerceAtLeast(0)
            return RunProgress(done = done, total = done + downloads.work)
        }
    }
}
