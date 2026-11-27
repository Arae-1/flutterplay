// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.ui.settings.formatCacheLimitMib
import local.arae.flutterplay.ui.settings.moved
import local.arae.flutterplay.ui.theme.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SettingsRepositoryTest {
    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun concurrentUpdatesAndReordersPersistAcrossReload() = runBlocking {
        val storeFile = tempFolder.root.resolve("persist.preferences_pb")
        val firstScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
        val firstStore = PreferenceDataStoreFactory.create(scope = firstScope) { storeFile }
        val repo = SettingsRepository(firstStore)
        val updated = try {
            val initial = repo.settings.filterNotNull().first()
            val expectedTabs = initial.tabs.moved(0, 3)
            val expectedTiles = initial.homeTiles.moved(1, 0)

            val jobs = listOf(
                repo.update { it.copy(themeMode = ThemeMode.Dark) },
                repo.update { it.copy(tabs = it.tabs.moved(0, 3)) },
                repo.update { it.copy(homeTiles = it.homeTiles.moved(1, 0)) },
                repo.update { it.copy(chips = it.chips.copy(speed = true)) },
            )
            jobs.forEach { it.join() }

            val current = repo.settings.value!!
            assertEquals(ThemeMode.Dark, current.themeMode)
            assertEquals(expectedTabs, current.tabs)
            assertEquals(expectedTiles, current.homeTiles)
            assertEquals(true, current.chips.speed)
            current
        } finally {
            repo.close()
            firstScope.coroutineContext[Job]?.cancelAndJoin()
        }

        // A fresh repository reading the same DataStore file sees every persisted change.
        val secondScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
        val secondStore = PreferenceDataStoreFactory.create(scope = secondScope) { storeFile }
        val reloadedRepo = SettingsRepository(secondStore)
        try {
            val reloaded = reloadedRepo.settings.filterNotNull().first()
            assertEquals(updated, reloaded)
        } finally {
            reloadedRepo.close()
            secondScope.coroutineContext[Job]?.cancelAndJoin()
        }
    }

    @Test
    fun cacheLimitFormattingUsesCleanBinaryUnits() {
        fun format(mib: Int) = formatCacheLimitMib(
            mib = mib,
            offLabel = "Off",
            mibLabel = { "$it MiB" },
            gibLabel = { "$it GiB" },
        )
        assertEquals("Off", format(0))
        assertEquals("64 MiB", format(64))
        assertEquals("128 MiB", format(128))
        assertEquals("256 MiB", format(256))
        assertEquals("512 MiB", format(512))
        assertEquals("1 GiB", format(1024))
        assertEquals("2 GiB", format(2048))
        assertEquals("5 GiB", format(5120))
    }
}
