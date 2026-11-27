// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.view.View
import android.widget.RemoteViews
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.R
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.loadCoverBitmap

/**
 * Observes [CoreSession.player] and [CoreSession.queue] and pushes updates to all
 * placed home screen widget instances.
 */
class PlaybackWidgetUpdater(
    private val context: Context,
    private val core: CoreSession,
    private val scope: CoroutineScope,
) {
    private val labels = WidgetLabels(
        idleTitle = context.getString(R.string.widget_nothing_playing),
        idleSubtitle = context.getString(R.string.app_name),
        unknownTitle = context.getString(R.string.widget_unknown_title),
        unknownArtist = context.getString(R.string.widget_unknown_artist),
    )

    private val refreshTick = MutableStateFlow(0L)
    private var started = false
    private var coverJob: Job? = null
    private var cachedCoverId: String = ""
    private var cachedBitmap: Bitmap? = null

    fun start() {
        if (started) return
        started = true
        scope.launch {
            combine(core.player, core.queue, refreshTick) { player, queue, tick ->
                resolveWidgetState(player, queue, labels) to tick
            }
                .distinctUntilChanged()
                .collect { (state, _) ->
                    updateWidgets(state)
                }
        }
    }

    /** Triggers an immediate widget refresh (for example from [PlaybackWidgetProvider.onUpdate]). */
    fun refresh() {
        refreshTick.value += 1
    }

    private fun updateWidgets(state: PlaybackWidgetState) {
        val manager = AppWidgetManager.getInstance(context)
        val component = ComponentName(context, PlaybackWidgetProvider::class.java)
        val ids = manager.getAppWidgetIds(component)
        if (ids.isEmpty()) return

        if (state.coverArtId.isEmpty()) {
            coverJob?.cancel()
            cachedCoverId = ""
            cachedBitmap = null
        }

        val bitmap = if (state.coverArtId.isNotEmpty() && cachedCoverId == state.coverArtId) {
            cachedBitmap
        } else {
            null
        }
        manager.updateAppWidget(ids, buildRemoteViews(state, bitmap))

        if (state.coverArtId.isNotEmpty() && cachedCoverId != state.coverArtId) {
            val targetCoverId = state.coverArtId
            coverJob?.cancel()
            coverJob = scope.launch {
                val loaded = withContext(Dispatchers.IO) {
                    runCatching { loadScaledCover(targetCoverId) }.getOrNull()
                }
                if (loaded != null) {
                    cachedCoverId = targetCoverId
                    cachedBitmap = loaded
                    val currentIds = manager.getAppWidgetIds(component)
                    if (currentIds.isNotEmpty()) {
                        manager.updateAppWidget(currentIds, buildRemoteViews(state, loaded))
                    }
                }
            }
        }
    }

    private suspend fun loadScaledCover(coverArtId: String): Bitmap {
        val raw = loadCoverBitmap(context, core, coverArtId, COVER_SIZE_PX)
        val (targetW, targetH) = scaleToMaxDimension(raw.width, raw.height, COVER_SIZE_PX)
        if (targetW <= 0 || targetH <= 0 || (targetW == raw.width && targetH == raw.height)) {
            return raw
        }
        return Bitmap.createScaledBitmap(raw, targetW, targetH, true)
    }

    private fun buildRemoteViews(state: PlaybackWidgetState, cover: Bitmap?): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_playback)
        views.setTextViewText(R.id.widget_title, state.title)
        views.setTextViewText(R.id.widget_subtitle, state.subtitle)

        if (cover != null) {
            views.setImageViewBitmap(R.id.widget_cover, cover)
            views.setViewVisibility(R.id.widget_cover, View.VISIBLE)
            views.setViewVisibility(R.id.widget_cover_placeholder, View.GONE)
        } else {
            views.setViewVisibility(R.id.widget_cover, View.GONE)
            views.setViewVisibility(R.id.widget_cover_placeholder, View.VISIBLE)
        }

        val playPauseIcon = if (state.isPlaying) R.drawable.ic_pause else R.drawable.ic_play_arrow
        val playPauseDesc = context.getString(if (state.isPlaying) R.string.pill_pause else R.string.pill_play)
        views.setImageViewResource(R.id.widget_play_pause, playPauseIcon)
        views.setContentDescription(R.id.widget_play_pause, playPauseDesc)

        views.setOnClickPendingIntent(R.id.widget_root, openAppPendingIntent())
        views.setOnClickPendingIntent(R.id.widget_previous, actionPendingIntent(PlaybackWidgetProvider.ACTION_PREVIOUS, 1))
        views.setOnClickPendingIntent(R.id.widget_play_pause, actionPendingIntent(PlaybackWidgetProvider.ACTION_PLAY_PAUSE, 2))
        views.setOnClickPendingIntent(R.id.widget_next, actionPendingIntent(PlaybackWidgetProvider.ACTION_NEXT, 3))
        return views
    }

    private fun openAppPendingIntent(): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        return PendingIntent.getActivity(
            context,
            0,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    private fun actionPendingIntent(action: String, requestCode: Int): PendingIntent {
        val intent = Intent(context, PlaybackWidgetProvider::class.java).setAction(action)
        return PendingIntent.getBroadcast(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    private companion object {
        const val COVER_SIZE_PX = 256
    }
}
