// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import local.arae.araeplay.core.DownloadsView
import local.arae.araeplay.core.PinRow
import local.arae.araeplay.core.StopReasonView

/** The state of a pinned item for the screens (OFFLINE_DESIGN.md, section 4.2). */
enum class PinState { None, Waiting, Downloading, Ready, Failed }

/**
 * The state of an item from its pin row and the state of the downloads. A pin with songs that wait is "Downloading" while the
 * downloader runs and "Waiting" while something holds it. A pin with failed songs and no song that waits is "Failed".
 */
fun pinState(row: PinRow?, downloads: DownloadsView?): PinState = when {
    row == null -> PinState.None
    row.pendingCount > 0 ->
        if (downloads == null || downloads.stopReason == StopReasonView.NONE) PinState.Downloading else PinState.Waiting
    row.failedCount > 0 -> PinState.Failed
    else -> PinState.Ready
}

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
