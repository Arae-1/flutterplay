// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.widget

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.playback.PlaybackService

/**
 * Home screen widget provider that displays the current song and dispatches playback controls
 * to [FlutterplayApplication.core].
 */
class PlaybackWidgetProvider : AppWidgetProvider() {

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        val app = context.applicationContext as FlutterplayApplication
        app.widgetUpdater.refresh()
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        val app = context.applicationContext as FlutterplayApplication
        when (intent.action) {
            ACTION_PLAY_PAUSE -> {
                val playing = app.core.player.value?.playing == true
                if (playing) {
                    app.core.library.pause()
                } else if (app.core.queue.value.isNotEmpty()) {
                    ensurePlaybackService(context, app)
                    app.core.library.resume()
                }
            }
            ACTION_PREVIOUS -> if (app.core.queue.value.isNotEmpty()) {
                ensurePlaybackService(context, app)
                app.core.library.previous()
            }
            ACTION_NEXT -> if (app.core.queue.value.isNotEmpty()) {
                ensurePlaybackService(context, app)
                app.core.library.next()
            }
        }
    }

    private fun ensurePlaybackService(context: Context, app: FlutterplayApplication) {
        if (app.playbackSessionToken == null) {
            runCatching {
                context.startForegroundService(Intent(context, PlaybackService::class.java))
            }
        }
    }

    companion object {
        const val ACTION_PLAY_PAUSE = "local.arae.flutterplay.widget.ACTION_PLAY_PAUSE"
        const val ACTION_PREVIOUS = "local.arae.flutterplay.widget.ACTION_PREVIOUS"
        const val ACTION_NEXT = "local.arae.flutterplay.widget.ACTION_NEXT"
    }
}
