// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.offline

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import local.arae.flutterplay.FlutterplayApplication

/** The actions "Pause" and "Resume" of the notification of the downloads. */
class DownloadsActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val core = (context.applicationContext as FlutterplayApplication).core.library
        when (intent.action) {
            DownloadsNotification.ACTION_PAUSE -> core.pauseDownloads()
            DownloadsNotification.ACTION_RESUME -> core.resumeDownloads()
        }
    }
}
