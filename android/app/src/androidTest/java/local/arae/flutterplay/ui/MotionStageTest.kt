// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.theme.SeedPresets
import local.arae.flutterplay.ui.theme.ThemeMode
import org.junit.After
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A stage for the motion checks by hand (MOBILE_TESTING.md, "Motion screenshots"). The test signs in, plays three songs, opens the app,
 * and then waits for commands that arrive in a file, so that `adb` can swipe and take screenshots of the running app. It does nothing
 * without `-e stageSeconds <n>`. The file is `/sdcard/Android/data/local.arae.flutterplay/files/stage-command`. Each line is one command:
 * `seed <index>` (colour source Seed), `dark` or `light`, `wallpaper`. The test ends after the time or with the command `end`.
 */
@RunWith(AndroidJUnit4::class)
class MotionStageTest {
    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication
    private val seconds = InstrumentationRegistry.getArguments().getString("stageSeconds")?.toIntOrNull()

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(seconds != null)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        // No Compose test rule: the rule steps the clock of the composition only while the test waits for idle, so the screen would stand still.
        Thread.sleep(LAUNCH_MS)
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null && seconds != null) {
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    @Test
    fun theStageWaitsForCommands() {
        core.library.playSongs(listOf("s0-0-0", "s0-0-1", "s0-0-2"), 0u)
        val file = File(app.getExternalFilesDir(null), "stage-command")
        val end = System.nanoTime() + seconds!! * 1_000_000_000L
        while (System.nanoTime() < end) {
            if (file.exists()) {
                val lines = file.readLines()
                file.delete()
                if (lines.any { it.trim() == "end" }) return
                lines.forEach(::run)
            }
            Thread.sleep(50)
        }
    }

    private fun run(line: String) {
        val words = line.trim().split(" ")
        when (words[0]) {
            "seed" -> app.settings.update {
                it.copy(colorSource = ColorSourceKind.Seed, seedArgb = SeedPresets.all[words[1].toInt()])
            }
            "wallpaper" -> app.settings.update { it.copy(colorSource = ColorSourceKind.Wallpaper) }
            "dark" -> app.settings.update { it.copy(themeMode = ThemeMode.Dark) }
            "light" -> app.settings.update { it.copy(themeMode = ThemeMode.Light) }
        }
    }

    private companion object {
        const val LAUNCH_MS = 3_000L
    }
}
