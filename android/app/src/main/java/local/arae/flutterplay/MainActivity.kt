// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import local.arae.flutterplay.perf.PerfTimings
import local.arae.flutterplay.playback.PlaybackService

class MainActivity : ComponentActivity() {
    private val frameMonitor = PerfTimings.FrameMonitor()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        frameMonitor.start()
        enableEdgeToEdge()
        startServiceWhenPlaybackStarts()
        requestDownloadsScreen(intent)
        handleIncomingShare(intent)
        setContent { FlutterplayRoot() }
    }

    override fun onStart() {
        super.onStart()
        frameMonitor.attach(window)
    }

    override fun onStop() {
        frameMonitor.detach()
        super.onStop()
    }

    override fun onDestroy() {
        frameMonitor.stop()
        super.onDestroy()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        requestDownloadsScreen(intent)
        handleIncomingShare(intent)
    }

    /** The notification of the downloads opens the screen "Downloads". The shell shows it when it runs. */
    private fun requestDownloadsScreen(intent: Intent?) {
        if (intent?.getBooleanExtra(EXTRA_OPEN_DOWNLOADS, false) == true) {
            (application as FlutterplayApplication).downloadsRequested.value = true
        }
    }

    /** Incoming `ACTION_SEND` (`text/plain`) delivers a queue or playlist code to the app shell. */
    private fun handleIncomingShare(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim()
            if (!text.isNullOrEmpty()) {
                (application as FlutterplayApplication).sharedTextRequested.value = text
            }
        }
    }

    /**
     * The service holds the media session and the notification. Nothing binds to it (the app has no `MediaController`), so the app
     * starts it when the core starts to load or to play a song. The activity is visible then, and the system allows the start.
     * The service ends itself with the Stop button. The next playback starts it again.
     */
    private fun startServiceWhenPlaybackStarts() {
        val core = (application as FlutterplayApplication).core
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                core.player
                    .map { it != null && (it.playing || it.loading) }
                    .distinctUntilChanged()
                    .filter { it }
                    .collect { startService(Intent(this@MainActivity, PlaybackService::class.java)) }
            }
        }
    }

    companion object {
        /** The extra of the intent that asks for the screen "Downloads". */
        const val EXTRA_OPEN_DOWNLOADS = "local.arae.flutterplay.extra.OPEN_DOWNLOADS"
    }
}
