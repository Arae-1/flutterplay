// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper

/**
 * Coordinates a single [AudioManager.AUDIOFOCUS_GAIN] request across both [ExoAudioPlayer] decks.
 * Keeping focus outside ExoPlayer prevents the secondary crossfade deck from stealing focus from
 * the primary deck and triggering an unintended pause. Main thread only.
 */
class AudioFocusController(
    context: Context,
    private val onPause: () -> Unit,
    private val onResume: () -> Unit,
    private val onDuck: (Boolean) -> Unit,
) {
    private val audioManager = context.getSystemService(AudioManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private val activeDecks = mutableSetOf<ExoAudioPlayer>()
    private var hasFocus = false
    private var pausedForTransientLoss = false

    private val listener = AudioManager.OnAudioFocusChangeListener { focusChange ->
        when (focusChange) {
            AudioManager.AUDIOFOCUS_GAIN -> {
                hasFocus = true
                onDuck(false)
                if (pausedForTransientLoss) {
                    pausedForTransientLoss = false
                    onResume()
                }
            }
            AudioManager.AUDIOFOCUS_LOSS -> {
                hasFocus = false
                pausedForTransientLoss = false
                onDuck(false)
                abandonFocus()
                onPause()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                hasFocus = false
                pausedForTransientLoss = true
                onPause()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                onDuck(true)
            }
        }
    }

    private val focusRequest: AudioFocusRequest = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build(),
        )
        .setOnAudioFocusChangeListener(listener, handler)
        .build()

    fun onDeckPlaying(deck: ExoAudioPlayer) {
        activeDecks.add(deck)
        pausedForTransientLoss = false
        if (hasFocus) return
        val granted = audioManager?.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        if (granted) {
            hasFocus = true
            onDuck(false)
        } else {
            activeDecks.remove(deck)
            onPause()
        }
    }

    fun onDeckStopped(deck: ExoAudioPlayer) {
        activeDecks.remove(deck)
        if (activeDecks.isEmpty() && !pausedForTransientLoss) {
            abandonFocus()
        }
    }

    private fun abandonFocus() {
        hasFocus = false
        audioManager?.abandonAudioFocusRequest(focusRequest)
    }
}
