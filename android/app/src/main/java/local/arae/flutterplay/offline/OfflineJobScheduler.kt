// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.offline

import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Context
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.DownloadsView
import local.arae.flutterplay.data.jobWanted

/**
 * Schedules the download job while files wait and the app is visible (OFFLINE_DESIGN.md, section 9.2). The system allows a user-initiated
 * data transfer job only while the app is visible, so the app schedules it then. The job goes on after the user leaves the app.
 *
 * The system does not run a job again after it stopped the job (a timeout, a constraint): the retry of the system stays "ready" and never
 * starts (checked on the emulator, O7). So a stop calls [jobStopped], and the scheduler schedules a new job when the app is visible.
 * When the app is not visible, the job comes back at the next time the app is visible, because that changes the inputs.
 */
class OfflineJobScheduler(private val context: Context, scope: CoroutineScope, downloads: Flow<DownloadsView?>, visible: StateFlow<Boolean>, wifiOnly: Flow<Boolean>) {
    private val jobs = context.getSystemService(JobScheduler::class.java)
    private val stops = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** What the scheduler needs to decide: files wait, the app is visible, the network rule, and the size of the files that wait. */
    private data class Want(val wanted: Boolean, val visible: Boolean, val wifiOnly: Boolean, val pendingBytes: Long)

    @Volatile
    private var latest = Want(wanted = false, visible = false, wifiOnly = true, pendingBytes = 0)

    init {
        scope.launch {
            combine(downloads, visible, wifiOnly) { state, isVisible, onlyWifi -> Want(jobWanted(state), isVisible, onlyWifi, state?.pendingBytes ?: 0) }
                .onEach { latest = it }
                // The count of bytes changes with each file. It must not schedule the job again: that would stop the job that runs.
                .distinctUntilChanged { a, b -> a.copy(pendingBytes = 0) == b.copy(pendingBytes = 0) }
                .collect { schedule(it) }
        }
        scope.launch {
            stops.collect {
                delay(RESCHEDULE_DELAY_MS)
                schedule(latest)
            }
        }
    }

    /** The system stopped the job. Schedule a new job when files still wait and the app is visible. */
    fun jobStopped() {
        stops.tryEmit(Unit)
    }

    private fun schedule(want: Want) {
        if (!want.wanted || !want.visible) return
        val network = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .apply { if (want.wifiOnly) addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) }
            .build()
        val info = JobInfo.Builder(OfflineJobService.JOB_ID, ComponentName(context, OfflineJobService::class.java))
            .apply {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    setUserInitiated(true)
                }
            }
            .setRequiredNetwork(network)
            .setEstimatedNetworkBytes(want.pendingBytes.coerceAtLeast(1), 0)
            .build()
        if (jobs.schedule(info) != JobScheduler.RESULT_SUCCESS) Log.w(TAG, "The system refused the download job")
    }

    private companion object {
        const val TAG = "OfflineJob"
        const val RESCHEDULE_DELAY_MS = 1000L
    }
}
