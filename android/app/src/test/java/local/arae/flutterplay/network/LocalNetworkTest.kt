// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import java.net.InetAddress
import java.net.UnknownHostException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalNetworkTest {
    private fun v4(a: Int, b: Int, c: Int, d: Int): InetAddress =
        InetAddress.getByAddress(byteArrayOf(a.toByte(), b.toByte(), c.toByte(), d.toByte()))

    private fun v6(vararg head: Int): InetAddress {
        val bytes = ByteArray(16)
        head.forEachIndexed { index, value -> bytes[index] = value.toByte() }
        bytes[15] = 1
        return InetAddress.getByAddress(bytes)
    }

    @Test
    fun theLimitsOfThePrivateIpv4RangesAreExact() {
        assertTrue(LocalNetwork.isLocal(v4(10, 0, 0, 1)))
        assertTrue(LocalNetwork.isLocal(v4(10, 255, 255, 254)))
        assertTrue(LocalNetwork.isLocal(v4(172, 16, 0, 1)))
        assertTrue(LocalNetwork.isLocal(v4(172, 31, 255, 254)))
        assertFalse(LocalNetwork.isLocal(v4(172, 15, 255, 254)))
        assertFalse(LocalNetwork.isLocal(v4(172, 32, 0, 1)))
        assertTrue(LocalNetwork.isLocal(v4(192, 168, 0, 1)))
        assertFalse(LocalNetwork.isLocal(v4(192, 169, 0, 1)))
        assertTrue(LocalNetwork.isLocal(v4(169, 254, 1, 1)))
        assertTrue(LocalNetwork.isLocal(v4(100, 64, 0, 1)))
        assertTrue(LocalNetwork.isLocal(v4(100, 127, 255, 254)))
        assertFalse(LocalNetwork.isLocal(v4(100, 63, 255, 254)))
        assertFalse(LocalNetwork.isLocal(v4(100, 128, 0, 1)))
    }

    @Test
    fun loopbackAndPublicAddressesAreNotLocal() {
        assertFalse(LocalNetwork.isLocal(v4(127, 0, 0, 1)))
        // The documentation ranges of RFC 5737 and RFC 3849.
        assertFalse(LocalNetwork.isLocal(v4(192, 0, 2, 10)))
        assertFalse(LocalNetwork.isLocal(v4(198, 51, 100, 10)))
        assertFalse(LocalNetwork.isLocal(v4(203, 0, 113, 10)))
        assertFalse(LocalNetwork.isLocal(v6(0x20, 0x01, 0x0d, 0xb8)))
    }

    @Test
    fun theIpv6UniqueLocalAndLinkLocalRangesAreLocal() {
        assertTrue(LocalNetwork.isLocal(v6(0xfc, 0x00)))
        assertTrue(LocalNetwork.isLocal(v6(0xfd, 0x12, 0x34)))
        assertTrue(LocalNetwork.isLocal(v6(0xfe, 0x80)))
        assertTrue(LocalNetwork.isLocal(v6(0xfe, 0xbf)))
        assertFalse(LocalNetwork.isLocal(v6(0xfe, 0xc0)))
        assertFalse(LocalNetwork.isLocal(v6(0xfb, 0xff)))
    }

    @Test
    fun theHostComesFromTheAddressAsTyped() {
        assertEquals("music.example", LocalNetwork.hostOf("music.example:4533"))
        assertEquals("music.example", LocalNetwork.hostOf("  http://Music.Example:4533/app "))
        assertEquals("192.0.2.10", LocalNetwork.hostOf("http://192.0.2.10:4533"))
        assertNull(LocalNetwork.hostOf(""))
        assertNull(LocalNetwork.hostOf("https://"))
    }

    @Test
    fun aNameThatEndsInLocalIsLocalWithoutAResolve() {
        assertTrue(LocalNetwork.addressIsLocal("http://music.local:4533") { error("no resolve") })
        assertTrue(LocalNetwork.addressIsLocal("http://MUSIC.LOCAL") { error("no resolve") })
    }

    @Test
    fun aNameIsLocalWhenOneResolvedAddressIsLocal() {
        val resolve = { _: String -> listOf(v4(192, 0, 2, 10), v4(10, 1, 2, 3)) }
        assertTrue(LocalNetwork.addressIsLocal("nas.example", resolve))
        assertFalse(LocalNetwork.addressIsLocal("nas.example") { listOf(v4(192, 0, 2, 10)) })
    }

    @Test
    fun aNameThatDoesNotResolveIsNotLocal() {
        assertFalse(LocalNetwork.addressIsLocal("nas.example") { throw UnknownHostException(it) })
        assertFalse(LocalNetwork.addressIsLocal("https://") { error("no resolve") })
    }
}
