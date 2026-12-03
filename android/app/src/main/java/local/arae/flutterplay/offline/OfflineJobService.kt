// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.offline

import android.app.Notification
import android.app.NotificationManager
import android.app.job.JobParameters
import android.app.job.JobService
import android.os.Build
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.sample
import kotlinx.coroutines.launch
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.core.DownloadsView
import local.arae.flutterplay.core.StopReasonView
import local.arae.flutterplay.data.JobStep
import local.arae.flutterplay.data.RunProgress
import local.arae.flutterplay.data.jobStep

/**
 * The user-initiated data transfer job that keeps the process alive while files download (OFFLINE_DESIGN.md, section 9.2).
 * The core does the transfers. This job shows the notification and ends when no file waits or the downloads stop for a problem.
 * The job runs only for the time of the work: a pause keeps it, with the action "Resume" in the notification.
 */
class OfflineJobService : JobService() {
    private var scope: CoroutineScope? = null
    private var detachNotification = false

    override fun onStartJob(params: JobParameters): Boolean {
        val app = application as FlutterplayApplication
        val core = app.core
        detachNotification = false
        DownloadsNotification.createChannel(this)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default).also { this.scope = it }
        scope.launch {
            val first = core.downloads.filterNotNull().first()
            val readyAtStart = first.ready
            show(params, RunProgress.of(first, readyAtStart), first)
            core.downloads.filterNotNull().sample(NOTIFICATION_INTERVAL_MS).collect { downloads ->
                when (val step = jobStep(downloads)) {
                    JobStep.Continue -> show(params, RunProgress.of(downloads, readyAtStart), downloads)
                    JobStep.Finish -> finish(params)
                    is JobStep.Problem -> {
                        detachNotification = true
                        postNotification(params, DownloadsNotification.problem(this@OfflineJobService, step.reason), detachOnEnd = true)
                        finish(params)
                    }
                }
            }
        }
        return true
    }

    /** The work that this job does is the work of the core. A stop of the system leaves the files as they are: the core saves its state. */
    override fun onStopJob(params: JobParameters): Boolean {
        Log.i(TAG, "The system stopped the download job, reason ${params.stopReason}")
        scope?.cancel()
        scope = null
        clearNotificationIfNeeded()
        val app = application as FlutterplayApplication
        val downloads = app.core.downloads.value
        // The retry of the system does not start (see OfflineJobScheduler), so the app schedules a new job when it is visible.
        app.offlineJobs.jobStopped()
        // The system keeps its retry when files still wait and the user did not pause. It is the way back when the app is not visible.
        return downloads != null && jobStep(downloads) == JobStep.Continue && downloads.stopReason != StopReasonView.USER_PAUSED
    }

    override fun onDestroy() {
        scope?.cancel()
        clearNotificationIfNeeded()
        super.onDestroy()
    }

    private fun show(params: JobParameters, progress: RunProgress, downloads: DownloadsView) {
        val paused = downloads.stopReason == StopReasonView.USER_PAUSED
        postNotification(params, DownloadsNotification.progress(this, progress, paused), detachOnEnd = false)
    }

    private fun postNotification(params: JobParameters, notification: Notification, detachOnEnd: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val policy = if (detachOnEnd) JOB_END_NOTIFICATION_POLICY_DETACH else JOB_END_NOTIFICATION_POLICY_REMOVE
            setNotification(params, NOTIFICATION_ID, notification, policy)
        } else {
            getSystemService(NotificationManager::class.java)?.notify(NOTIFICATION_ID, notification)
        }
    }

    private fun clearNotificationIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE && !detachNotification) {
            getSystemService(NotificationManager::class.java)?.cancel(NOTIFICATION_ID)
        }
    }

    private fun finish(params: JobParameters) {
        scope?.cancel()
        scope = null
        clearNotificationIfNeeded()
        jobFinished(params, false)
    }

    companion object {
        const val JOB_ID = 4711
        private const val NOTIFICATION_ID = 4712
        private const val NOTIFICATION_INTERVAL_MS = 1000L
        private const val TAG = "OfflineJob"
    }
}
