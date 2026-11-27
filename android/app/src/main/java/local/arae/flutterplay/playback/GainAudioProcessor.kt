// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.pow
import kotlin.math.roundToInt

/**
 * Applies the ReplayGain of the core to the audio (ANDROID_ARCHITECTURE.md, section 6.4). `ExoPlayer.setVolume` takes 0 to 1 only,
 * so it cannot raise a quiet song. `GainProcessor` of Media3 1.11.1 takes a factor from 0 to 1 as well. This processor takes any gain.
 *
 * It handles 16-bit PCM and float PCM. A sample that the gain pushes over full scale is held at full scale (16-bit) or left to the
 * output (float). A format that it does not handle makes it inactive: the audio plays with no gain.
 *
 * [gainDb] can change at any time, from any thread. The new value applies to the next buffer.
 */
@OptIn(UnstableApi::class)
class GainAudioProcessor : BaseAudioProcessor() {
    @Volatile
    private var factor = 1f

    /** The gain that applies now, in dB. A value that is not a number is 0 dB. */
    @Volatile
    var gainDb: Double = 0.0
        set(value) {
            field = if (value.isNaN()) 0.0 else value
            factor = 10.0.pow(field / DB_PER_DECADE).toFloat()
        }

    private val processed = java.util.concurrent.atomic.AtomicLong()

    /** The bytes that went through the processor since the start. The tests read it to see that the audio passes here. */
    val processedBytes: Long get() = processed.get()

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat = when (inputAudioFormat.encoding) {
        C.ENCODING_PCM_16BIT, C.ENCODING_PCM_FLOAT -> inputAudioFormat
        else -> AudioFormat.NOT_SET
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        val output = replaceOutputBuffer(size)
        val gain = factor
        if (inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT) {
            while (inputBuffer.remaining() >= Float.SIZE_BYTES) output.putFloat(inputBuffer.getFloat() * gain)
        } else {
            while (inputBuffer.remaining() >= Short.SIZE_BYTES) {
                val sample = (inputBuffer.getShort() * gain).roundToInt()
                output.putShort(sample.coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort())
            }
        }
        output.flip()
        processed.addAndGet(size.toLong())
    }

    private companion object {
        const val DB_PER_DECADE = 20.0
    }
}
