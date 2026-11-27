// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.offline

import android.app.job.JobParameters
import android.app.job.JobService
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

    override fun onStartJob(params: JobParameters): Boolean {
        val app = application as FlutterplayApplication
        val core = app.core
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
                        setNotification(
                            params,
                            NOTIFICATION_ID,
                            DownloadsNotification.problem(this@OfflineJobService, step.reason),
                            JOB_END_NOTIFICATION_POLICY_DETACH,
                        )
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
        val app = application as FlutterplayApplication
        val downloads = app.core.downloads.value
        // The retry of the system does not start (see OfflineJobScheduler), so the app schedules a new job when it is visible.
        app.offlineJobs.jobStopped()
        // The system keeps its retry when files still wait and the user did not pause. It is the way back when the app is not visible.
        return downloads != null && jobStep(downloads) == JobStep.Continue && downloads.stopReason != StopReasonView.USER_PAUSED
    }

    override fun onDestroy() {
        scope?.cancel()
        super.onDestroy()
    }

    private fun show(params: JobParameters, progress: RunProgress, downloads: DownloadsView) {
        val paused = downloads.stopReason == StopReasonView.USER_PAUSED
        setNotification(
            params,
            NOTIFICATION_ID,
            DownloadsNotification.progress(this, progress, paused),
            JOB_END_NOTIFICATION_POLICY_REMOVE,
        )
    }

    private fun finish(params: JobParameters) {
        scope?.cancel()
        scope = null
        jobFinished(params, false)
    }

    companion object {
        const val JOB_ID = 4711
        private const val NOTIFICATION_ID = 4712
        private const val NOTIFICATION_INTERVAL_MS = 1000L
        private const val TAG = "OfflineJob"
    }
}
