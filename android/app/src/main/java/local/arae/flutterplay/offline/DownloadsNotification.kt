// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.offline

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.R
import local.arae.flutterplay.core.StopReasonView
import local.arae.flutterplay.data.RunProgress

/** The notification of the download job (OFFLINE_DESIGN.md, section 4.8). The channel has a low importance: no sound and no pop-up. */
object DownloadsNotification {
    const val CHANNEL_ID = "downloads"
    const val ACTION_PAUSE = "local.arae.flutterplay.action.PAUSE_DOWNLOADS"
    const val ACTION_RESUME = "local.arae.flutterplay.action.RESUME_DOWNLOADS"

    fun createChannel(context: Context) {
        val channel = NotificationChannel(CHANNEL_ID, context.getString(R.string.dl_channel_name), NotificationManager.IMPORTANCE_LOW)
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    /** The notification of a run. [paused] shows the action "Resume" instead of "Pause". */
    fun progress(context: Context, progress: RunProgress, paused: Boolean): Notification {
        val title = if (paused) {
            context.resources.getQuantityString(R.plurals.dl_paused, progress.total - progress.done, progress.total - progress.done)
        } else {
            context.getString(R.string.dl_progress, progress.done, progress.total)
        }
        val builder = base(context, title).setOngoing(true).setProgress(progress.total.coerceAtLeast(1), progress.done, false)
        builder.addAction(action(context, if (paused) ACTION_RESUME else ACTION_PAUSE, if (paused) R.string.dl_resume else R.string.dl_pause))
        return builder.build()
    }

    /** The notification of a problem that ended the job. */
    fun problem(context: Context, reason: StopReasonView): Notification {
        val text = when (reason) {
            StopReasonView.DISK_FULL -> R.string.dl_problem_disk_full
            StopReasonView.NO_STORAGE -> R.string.dl_problem_no_storage
            else -> R.string.dl_problem_write
        }
        return base(context, context.getString(text)).setOngoing(false).build()
    }

    private fun base(context: Context, title: String): Notification.Builder {
        val open = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(MainActivity.EXTRA_OPEN_DOWNLOADS, true),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentIntent(open)
            .setOnlyAlertOnce(true)
    }

    private fun action(context: Context, name: String, label: Int): Notification.Action {
        val intent = PendingIntent.getBroadcast(
            context,
            0,
            // An explicit intent: the receiver has no intent filter, so an intent with an action only never reaches it.
            Intent(context, DownloadsActionReceiver::class.java).setAction(name),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Action.Builder(null, context.getString(label), intent).build()
    }
}
