// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import androidx.annotation.OptIn
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSession.ConnectionResult
import androidx.media3.session.MediaSession.MediaItemsWithStartPosition
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.guava.future
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.R
import local.arae.flutterplay.core.LibraryException

/**
 * The foreground service of the playback (ANDROID_ARCHITECTURE.md, section 6.2). It owns the `MediaLibrarySession`, which
 * provides the media notification, the media buttons, the system media controls, and the Android Auto browse tree.
 * The service does not own the player: the `Application` does, and the core drives it.
 *
 * `onTaskRemoved` keeps its default. The default keeps the service when the app is swiped away from the recent apps
 * while a session plays, and it stops the service otherwise.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaLibraryService() {
    private val app get() = application as FlutterplayApplication
    private var session: MediaLibrarySession? = null
    private val libraryTree by lazy {
        MediaLibraryTree(
            core = app.core,
            labels = TabLabels(
                root = getString(R.string.app_name),
                home = getString(R.string.tab_home),
                albums = getString(R.string.title_albums),
                artists = getString(R.string.title_artists),
                playlists = getString(R.string.tab_playlists),
                favourites = getString(R.string.tab_favourites),
            ),
        )
    }

    override fun onCreate() {
        super.onCreate()
        val stop = CommandButton.Builder(CommandButton.ICON_STOP)
            .setSessionCommand(STOP_COMMAND)
            .setDisplayName(getString(R.string.notification_stop))
            .build()
        val newSession = MediaLibrarySession.Builder(this, app.sessionPlayer, SessionCallback())
            .setSessionActivity(openAppIntent())
            .setBitmapLoader(CoverBitmapLoader(this, app.core, lifecycleScope))
            .setMediaButtonPreferences(listOf(stop))
            .build()
        session = newSession
        // The app has no MediaController, so no controller connects and calls onGetSession. The service adds the session itself.
        addSession(newSession)
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this)
                .setChannelName(R.string.notification_channel_playback)
                .build()
                .also { it.setSmallIcon(R.drawable.ic_notification) },
        )
        app.playbackSessionToken = newSession.platformToken
        setListener(StartListener())
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    override fun onDestroy() {
        clearListener()
        app.playbackSessionToken = null
        // The release removes the session from the player. It does not release the player: the Application owns it.
        session?.release()
        session = null
        super.onDestroy()
    }

    private fun openAppIntent(): PendingIntent =
        PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /** Pause playback and end the foreground service while preserving the user's queue. */
    private fun stopPlayback() {
        app.core.library.pause()
        pauseAllPlayersAndStopSelf()
    }

    /**
     * The system refused the foreground state (`ForegroundServiceStartNotAllowedException`): the app was in the background when the
     * playback needed it. Without the foreground state the service has no notification and the system can end the process, so the
     * playback stops. The user starts it again from the app, which starts the service from the foreground.
     */
    private inner class StartListener : Listener {
        override fun onForegroundServiceStartNotAllowedException() {
            pauseAllPlayersAndStopSelf()
        }
    }

    private inner class SessionCallback : MediaLibrarySession.Callback {
        override fun onConnectAsync(session: MediaSession, controller: MediaSession.ControllerInfo): ListenableFuture<ConnectionResult> {
            val result = ConnectionResult.AcceptedResultBuilder(session, controller)
            // The default commands have no custom command, so the button would be disabled. Trusted controllers get it:
            // the media notification, the system, and this app. Other apps get the untrusted defaults.
            if (controller.isTrusted) {
                result.setAvailableSessionCommands(
                    ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS.buildUpon().add(STOP_COMMAND).build(),
                )
            }
            return Futures.immediateFuture(result.build())
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            if (customCommand.customAction != ACTION_STOP || !controller.isTrusted) {
                return Futures.immediateFuture(SessionResult(SessionResult.RESULT_ERROR_NOT_SUPPORTED))
            }
            stopPlayback()
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }

        override fun onGetLibraryRoot(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> =
            Futures.immediateFuture(LibraryResult.ofItem(libraryTree.getLibraryRoot(), params))

        override fun onGetChildren(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            parentId: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = lifecycleScope.future {
            try {
                val items = libraryTree.getChildren(parentId, page, pageSize)
                    ?: return@future LibraryResult.ofError(SessionError.ERROR_BAD_VALUE, params)
                LibraryResult.ofItemList(ImmutableList.copyOf(items), params)
            } catch (_: LibraryException) {
                LibraryResult.ofError(SessionError.ERROR_UNKNOWN, params)
            }
        }

        override fun onGetItem(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            mediaId: String,
        ): ListenableFuture<LibraryResult<MediaItem>> = lifecycleScope.future {
            try {
                val item = libraryTree.getItem(mediaId)
                    ?: return@future LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
                LibraryResult.ofItem(item, null)
            } catch (_: LibraryException) {
                LibraryResult.ofError(SessionError.ERROR_UNKNOWN)
            }
        }

        override fun onSearch(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> = lifecycleScope.future {
            try {
                val count = libraryTree.search(query)
                session.notifySearchResultChanged(browser, query, count, params)
                LibraryResult.ofVoid(params)
            } catch (_: LibraryException) {
                LibraryResult.ofError(SessionError.ERROR_UNKNOWN, params)
            }
        }

        override fun onGetSearchResult(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = lifecycleScope.future {
            try {
                val items = libraryTree.getSearchResult(query, page, pageSize)
                LibraryResult.ofItemList(ImmutableList.copyOf(items), params)
            } catch (_: LibraryException) {
                LibraryResult.ofError(SessionError.ERROR_UNKNOWN, params)
            }
        }

        override fun onSetMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: List<MediaItem>,
            startIndex: Int,
            startPositionMs: Long,
        ): ListenableFuture<MediaItemsWithStartPosition> = lifecycleScope.future {
            val first = mediaItems.firstOrNull()
                ?: throw IllegalArgumentException("No media items provided.")
            val played = try {
                when {
                    first.mediaId.isNotEmpty() -> libraryTree.playMediaItem(first.mediaId)
                    !first.requestMetadata.searchQuery.isNullOrEmpty() ->
                        libraryTree.playSearch(first.requestMetadata.searchQuery!!)
                    else -> false
                }
            } catch (e: LibraryException) {
                throw IllegalStateException("Library error while starting playback", e)
            }
            if (!played) {
                throw UnsupportedOperationException("Unsupported media item: ${first.mediaId}")
            }
            MediaItemsWithStartPosition(mediaItems, C.INDEX_UNSET, C.TIME_UNSET)
        }
    }

    companion object {
        /** The action of the custom session command "Stop". */
        const val ACTION_STOP = "local.arae.flutterplay.STOP"
        private val STOP_COMMAND = SessionCommand(ACTION_STOP, Bundle.EMPTY)
    }
}
