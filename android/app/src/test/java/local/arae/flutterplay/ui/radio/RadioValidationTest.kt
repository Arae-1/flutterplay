// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.radio

import local.arae.flutterplay.navigation.Destination
import local.arae.flutterplay.ui.home.Tile
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RadioValidationTest {
    @Test
    fun acceptsHttpAndHttpsUrlsWithHost() {
        assertTrue(RadioValidation.isValidHttpUrl("http://radio.example/live"))
        assertTrue(RadioValidation.isValidHttpUrl("https://radio.example:8443/stream.mp3"))
        assertTrue(RadioValidation.isValidHttpUrl("  HTTPS://radio.example/live  "))
    }

    @Test
    fun rejectsEmptyOrNonHttpUrls() {
        assertFalse(RadioValidation.isValidHttpUrl(""))
        assertFalse(RadioValidation.isValidHttpUrl("   "))
        assertFalse(RadioValidation.isValidHttpUrl("ftp://radio.example/live"))
        assertFalse(RadioValidation.isValidHttpUrl("http://"))
        assertFalse(RadioValidation.isValidHttpUrl("not a url"))
    }

    @Test
    fun validatesStationWithOptionalHomepage() {
        assertTrue(RadioValidation.isValidStation("Radio One", "https://radio.example/live", ""))
        assertTrue(RadioValidation.isValidStation("Radio One", "http://radio.example/live", "https://radio.example"))
        assertFalse(RadioValidation.isValidStation("   ", "https://radio.example/live", ""))
        assertFalse(RadioValidation.isValidStation("Radio One", "ftp://radio.example/live", ""))
        assertFalse(RadioValidation.isValidStation("Radio One", "https://radio.example/live", "ftp://radio.example"))
    }

    @Test
    fun radioTileIsInLibraryTiles() {
        assertTrue(Tile.Radio in Tile.library)
        assertTrue(Tile.Radio.destination == Destination.Radio)
    }
}
