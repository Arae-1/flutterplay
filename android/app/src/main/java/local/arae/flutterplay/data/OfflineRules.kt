// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.ActiveFileView
import local.arae.flutterplay.core.DownloadsView
import local.arae.flutterplay.core.PinRow
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.SongOfflineState
import local.arae.flutterplay.core.StopReasonView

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

/** A row of the status block of the screen "Downloads" (OFFLINE_DESIGN.md, section 4.3). */
sealed interface DownloadStatus {
    /** The downloads stopped for a problem. The action is "Try again". */
    data class Problem(val reason: StopReasonView) : DownloadStatus

    /** Files load. [done] of [total] files of the pins are on the device. */
    data class Running(val done: Int, val total: Int) : DownloadStatus

    /** The rule "Download only on Wi-Fi" holds the files. The action is "Download now". */
    data object WaitsForWifi : DownloadStatus

    /** Offline mode holds the files. */
    data object WaitsForOnline : DownloadStatus

    /** The user paused the downloads. [waiting] files wait. */
    data class Paused(val waiting: Int) : DownloadStatus

    /** [count] files failed after the last try. The action is "Try again". */
    data class Failures(val count: Int) : DownloadStatus
}

/** The status rows of a state of the downloads, in the order of the screen. A part that does not apply has no row. */
fun downloadStatuses(downloads: DownloadsView?): List<DownloadStatus> {
    if (downloads == null) return emptyList()
    val waiting = downloads.work
    return buildList {
        when (downloads.stopReason) {
            StopReasonView.DISK_FULL, StopReasonView.WRITE_ERROR, StopReasonView.NO_STORAGE -> add(DownloadStatus.Problem(downloads.stopReason))
            StopReasonView.NONE -> if (waiting > 0) add(DownloadStatus.Running(downloads.ready, downloads.ready + waiting))
            StopReasonView.METERED -> if (waiting > 0) add(DownloadStatus.WaitsForWifi)
            StopReasonView.NOT_ALLOWED -> if (waiting > 0) add(DownloadStatus.WaitsForOnline)
            StopReasonView.USER_PAUSED -> if (waiting > 0) add(DownloadStatus.Paused(waiting))
            // No server, or a move of the folder: no row. The problem ends by itself, and the list shows the files.
            StopReasonView.NO_SERVER, StopReasonView.MOVING -> Unit
        }
        if (downloads.failed > 0) add(DownloadStatus.Failures(downloads.failed))
    }
}

/** The pins in the order of the screen: by name without regard to case, then by kind. The state never decides the order. */
fun List<PinRow>.inScreenOrder(): List<PinRow> = sortedWith(compareBy<PinRow> { it.name.lowercase() }.thenBy { it.kind })

/**
 * True when the network that came back shall end the offline mode: only the automatic mode ends this way. A manual choice of the user
 * stays until the user changes it, and a call `SetOfflineMode(false)` would end it (OFFLINE_DESIGN.md, section 11).
 */
fun networkEndsOffline(offline: OfflineKindView): Boolean = offline == OfflineKindView.AUTOMATIC

/** The lists show only the items that have a song on the device while the app is offline (OFFLINE_DESIGN.md, section 4.6). */
fun playableOnly(offline: OfflineKindView): Boolean = offline != OfflineKindView.ONLINE

/** The offline bar shows in offline mode only. A manual mode has the text "Offline mode is on.", the automatic mode names the server. */
fun offlineBarShown(offline: OfflineKindView): Boolean = offline != OfflineKindView.ONLINE
