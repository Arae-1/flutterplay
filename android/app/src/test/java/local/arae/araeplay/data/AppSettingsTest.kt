// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import local.arae.araeplay.navigation.Tab
import local.arae.araeplay.ui.home.HomeSection
import local.arae.araeplay.ui.home.Tile
import local.arae.araeplay.ui.theme.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class AppSettingsTest {
    @Test
    fun theDefaultsAreTheDesignDefaults() {
        val settings = AppSettings()
        assertEquals(listOf(Tab.Home, Tab.Library, Tab.Search, Tab.Queue), settings.barTabs)
        assertEquals(listOf(Tab.Playlists, Tab.Favourites, Tab.Settings), settings.hiddenTabs)
        assertEquals(listOf(Tile.Albums, Tile.Artists, Tile.Songs, Tile.Playlists, Tile.Favourites, Tile.Random), settings.shownTiles)
        assertEquals(HomeSection.entries, settings.shownSections)
        assertEquals(3, settings.homeColumns)
        assertEquals(0, settings.maxBitRate)
        assertEquals(TranscodeFormat.ServerDefault, settings.transcodeFormat)
    }

    @Test
    fun theSettingsSurviveTheKeys() {
        val changed = AppSettings(
            themeMode = ThemeMode.Dark,
            pureBlack = true,
            colorSource = ColorSourceKind.Seed,
            seedArgb = 0xFF112233.toInt(),
            tabs = AppSettings.defaultTabs().reversed(),
            homeColumns = 4,
            homeTiles = AppSettings.defaultTiles().reversed(),
            homeSections = HomeSection.entries.reversed().map { Choice(it, it != HomeSection.RandomAlbums) },
            progressFill = false,
            chips = ChipSettings(format = false, sleep = false),
            maxBitRate = 128,
            transcodeFormat = TranscodeFormat.Opus,
            cacheLimitMib = 512,
            notificationAsked = true,
        )
        val preferences = mutablePreferencesOf()
        SettingsKeys.write(preferences, changed)
        assertEquals(changed, SettingsKeys.read(preferences))
    }

    @Test
    fun aValueThatIsNotValidGivesTheDefault() {
        val preferences = mutablePreferencesOf(
            stringPreferencesKey("theme_mode") to "Purple",
            stringPreferencesKey("bar_tabs") to "Nothing:1,Home:0",
            stringPreferencesKey("transcode_format") to "Flac",
        )
        val settings = SettingsKeys.read(preferences)
        assertEquals(TranscodeFormat.ServerDefault, settings.transcodeFormat)
        assertEquals(ThemeMode.System, settings.themeMode)
        // The unknown name goes. Home is off. The tabs that the text does not name follow in the default order.
        assertEquals(Tab.Home, settings.tabs.first().item)
        assertEquals(false, settings.tabs.first().on)
        assertEquals(Tab.entries.toSet(), settings.tabs.map { it.item }.toSet())
    }

    @Test
    fun theBarKeepsBetweenTwoAndFourTabs() {
        var settings = AppSettings()
        settings = settings.withTab(Tab.Queue, false).withTab(Tab.Search, false)
        assertEquals(listOf(Tab.Home, Tab.Library), settings.barTabs)
        assertSame(settings, settings.withTab(Tab.Library, false))
        settings = settings.withTab(Tab.Playlists, true).withTab(Tab.Favourites, true)
        assertEquals(4, settings.barTabs.size)
        assertSame(settings, settings.withTab(Tab.Settings, true))
    }
}
