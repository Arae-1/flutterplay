// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.playback

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import androidx.annotation.OptIn
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSession.ConnectionResult
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import local.arae.araeplay.AraeplayApplication
import local.arae.araeplay.MainActivity
import local.arae.araeplay.R

/**
 * The foreground service of the playback (ANDROID_ARCHITECTURE.md, section 6.2). It owns the `MediaSession`, and the session gives
 * the media notification, the media buttons, and the system media controls. The service does not own the player: the
 * `Application` does, and the core drives it. The activity starts the service when the playback starts.
 *
 * `onTaskRemoved` keeps its default. The default keeps the service when the app is swiped away from the recent apps
 * while a session plays, and it stops the service otherwise.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private val app get() = application as AraeplayApplication
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val stop = CommandButton.Builder(CommandButton.ICON_STOP)
            .setSessionCommand(STOP_COMMAND)
            .setDisplayName(getString(R.string.notification_stop))
            .build()
        val newSession = MediaSession.Builder(this, app.sessionPlayer)
            .setCallback(SessionCallback())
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

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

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

    /** Pause, clear the queue (the core then unloads the file and the notification goes), and end the service now. */
    private fun stopPlayback() {
        app.core.library.pause()
        app.core.library.queueClear()
        pauseAllPlayersAndStopSelf()
    }

    /**
     * The system refused the foreground state (`ForegroundServiceStartNotAllowedException`): the app was in the background when the
     * playback needed it. Without the foreground state the service has no notification and the system can end the process, so the
     * playback stops. The user starts it again from the app, which starts the service from the foreground.
     */
    private inner class StartListener : MediaSessionService.Listener {
        override fun onForegroundServiceStartNotAllowedException() {
            pauseAllPlayersAndStopSelf()
        }
    }

    private inner class SessionCallback : MediaSession.Callback {
        override fun onConnectAsync(session: MediaSession, controller: MediaSession.ControllerInfo): ListenableFuture<ConnectionResult> {
            val result = ConnectionResult.AcceptedResultBuilder(session, controller)
            // The default commands have no custom command, so the button would be disabled. Trusted controllers get it:
            // the media notification, the system, and this app. Other apps get the untrusted defaults.
            if (controller.isTrusted) {
                result.setAvailableSessionCommands(ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon().add(STOP_COMMAND).build())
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
    }

    companion object {
        /** The action of the custom session command "Stop". */
        const val ACTION_STOP = "local.arae.araeplay.STOP"
        private val STOP_COMMAND = SessionCommand(ACTION_STOP, Bundle.EMPTY)
    }
}
