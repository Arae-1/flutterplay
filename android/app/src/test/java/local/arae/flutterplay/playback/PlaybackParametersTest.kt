// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(UnstableApi::class)
class PlaybackParametersTest {
    @Test
    fun defaultSpeedAndPitchProduceUnityParameters() {
        val params = ExoAudioPlayer.computePlaybackParameters(speed = 1f, pitch = 1f, pitchCorrection = true)
        assertEquals(1f, params.speed, 0.0001f)
        assertEquals(1f, params.pitch, 0.0001f)
    }

    @Test
    fun pitchCorrectionKeepsPitchIndependentOfSpeed() {
        val params = ExoAudioPlayer.computePlaybackParameters(speed = 1.5f, pitch = 1.25f, pitchCorrection = true)
        assertEquals(1.5f, params.speed, 0.0001f)
        assertEquals(1.25f, params.pitch, 0.0001f)
    }

    @Test
    fun disablingPitchCorrectionMultipliesSpeedAndPitch() {
        val params = ExoAudioPlayer.computePlaybackParameters(speed = 1.5f, pitch = 1.25f, pitchCorrection = false)
        assertEquals(1.5f, params.speed, 0.0001f)
        assertEquals(1.875f, params.pitch, 0.0001f)
    }

    @Test
    fun speedAndPitchClampToMedia3Bounds() {
        val low = ExoAudioPlayer.computePlaybackParameters(speed = 0.1f, pitch = 0.5f, pitchCorrection = false)
        assertEquals(0.25f, low.speed, 0.0001f)
        assertEquals(0.25f, low.pitch, 0.0001f)

        val high = ExoAudioPlayer.computePlaybackParameters(speed = 3.0f, pitch = 2.0f, pitchCorrection = false)
        assertEquals(3.0f, high.speed, 0.0001f)
        assertEquals(4.0f, high.pitch, 0.0001f)

        val maxSpeed = ExoAudioPlayer.computePlaybackParameters(speed = 5.0f, pitch = 1.0f, pitchCorrection = true)
        assertEquals(4.0f, maxSpeed.speed, 0.0001f)
        assertEquals(1.0f, maxSpeed.pitch, 0.0001f)
    }
}
