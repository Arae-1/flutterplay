// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.offline

import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Context
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import local.arae.araeplay.core.DownloadsView
import local.arae.araeplay.data.jobWanted

/**
 * Schedules the download job while files wait and the app is visible (OFFLINE_DESIGN.md, section 9.2). The system allows a user-initiated
 * data transfer job only while the app is visible, so the app schedules it then. The job goes on after the user leaves the app.
 */
class OfflineJobScheduler(private val context: Context, scope: CoroutineScope, downloads: Flow<DownloadsView?>, visible: StateFlow<Boolean>, wifiOnly: Flow<Boolean>) {
    private val jobs = context.getSystemService(JobScheduler::class.java)

    init {
        scope.launch {
            combine(downloads, visible, wifiOnly) { state, isVisible, onlyWifi -> Triple(jobWanted(state), isVisible, onlyWifi) to state }
                .distinctUntilChanged { a, b -> a.first == b.first }
                .collect { (key, state) ->
                    val (wanted, isVisible, onlyWifi) = key
                    if (wanted && isVisible) schedule(state?.pendingBytes ?: 0, onlyWifi)
                }
        }
    }

    private fun schedule(pendingBytes: Long, wifiOnly: Boolean) {
        val network = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .apply { if (wifiOnly) addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) }
            .build()
        val info = JobInfo.Builder(OfflineJobService.JOB_ID, ComponentName(context, OfflineJobService::class.java))
            .setUserInitiated(true)
            .setRequiredNetwork(network)
            .setEstimatedNetworkBytes(pendingBytes.coerceAtLeast(1), 0)
            .build()
        if (jobs.schedule(info) != JobScheduler.RESULT_SUCCESS) Log.w(TAG, "The system refused the download job")
    }

    private companion object {
        const val TAG = "OfflineJob"
    }
}
