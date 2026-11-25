// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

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
import local.arae.araeplay.playback.PlaybackService

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        startServiceWhenPlaybackStarts()
        val input = startupInput(intent)
        setContent { AraeplayRoot(input) }
    }

    /**
     * The service holds the media session and the notification. Nothing binds to it (the app has no `MediaController`), so the app
     * starts it when the core starts to load or to play a song. The activity is visible then, and the system allows the start.
     * The service ends itself with the Stop button. The next playback starts it again.
     */
    private fun startServiceWhenPlaybackStarts() {
        val core = (application as AraeplayApplication).core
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
}
