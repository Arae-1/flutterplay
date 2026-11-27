// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import java.io.File
import java.net.URI
import org.junit.Assert.assertEquals
import org.junit.Test

class MediaAddressTest {
    @Test
    fun anAddressOfTheServerStaysAsItIs() {
        assertEquals("http://192.0.2.10:4533/rest/stream?id=1&t=a%20b", mediaAddress("http://192.0.2.10:4533/rest/stream?id=1&t=a%20b"))
        assertEquals("https://music.example/rest/stream?id=1", mediaAddress("https://music.example/rest/stream?id=1"))
    }

    @Test
    fun aPathBecomesAFileAddressWithTheSameName() {
        val path = "/data/user/0/local.arae.flutterplay/files/core/offline/ab/cd/0123.flac"
        val address = URI(mediaAddress(path))
        assertEquals("file", address.scheme)
        assertEquals(path, address.path)
    }

    @Test
    fun theCharactersOfAnAddressInANameAreNotReadAsAddressParts() {
        val path = "/files/a b#c?d%e é.wav"
        val address = URI(mediaAddress(path))
        assertEquals("file", address.scheme)
        assertEquals(path, address.path)
        assertEquals(null, address.rawQuery)
        assertEquals(null, address.rawFragment)
        assertEquals(File(path), File(address.path))
    }
}
