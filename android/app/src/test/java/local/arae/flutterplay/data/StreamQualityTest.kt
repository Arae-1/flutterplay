// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class StreamQualityTest {
    private val wifi = StreamQuality(0, TranscodeFormat.ServerDefault)
    private val mobile = StreamQuality(128, TranscodeFormat.Mp3)
    private val settings = AppSettings(wifi = wifi, mobile = mobile)

    @Test
    fun aMeteredNetworkUsesTheMobileSetAndTheOthersUseTheWifiSet() {
        assertEquals(mobile, settings.qualityFor(metered = true))
        assertEquals(wifi, settings.qualityFor(metered = false))
    }

    @Test
    fun theActiveSetFollowsTheNetworkAndTheSettings() = runTest(UnconfinedTestDispatcher()) {
        val saved = MutableStateFlow(settings)
        val metered = MutableStateFlow(false)
        val seen = mutableListOf<StreamQuality>()
        val job = launch { activeStreamQuality(saved, metered).toList(seen) }

        metered.value = true
        assertEquals(listOf(wifi, mobile), seen)

        // A change of the set that is not active does not send a value.
        saved.value = settings.copy(wifi = StreamQuality(96, TranscodeFormat.Opus))
        assertEquals(listOf(wifi, mobile), seen)

        // A change of the active set does.
        saved.value = saved.value.copy(mobile = StreamQuality(192, TranscodeFormat.Mp3))
        metered.value = false
        assertEquals(
            listOf(wifi, mobile, StreamQuality(192, TranscodeFormat.Mp3), StreamQuality(96, TranscodeFormat.Opus)),
            seen,
        )
        job.cancel()
    }

    @Test
    fun twoSetsWithTheSameValuesSendNoNewValueWhenTheNetworkChanges() = runTest(UnconfinedTestDispatcher()) {
        val saved = MutableStateFlow(AppSettings(wifi = wifi, mobile = wifi))
        val metered = MutableStateFlow(false)
        val seen = mutableListOf<StreamQuality>()
        val job = launch { activeStreamQuality(saved, metered).toList(seen) }
        metered.value = true
        metered.value = false
        assertEquals(listOf(wifi), seen)
        job.cancel()
    }
}
