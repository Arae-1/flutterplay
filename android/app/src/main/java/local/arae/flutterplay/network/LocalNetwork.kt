// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Tells whether the app needs the permission "Nearby devices" (`ACCESS_LOCAL_NETWORK`) to reach an address.
 * Android 17 blocks TCP connections to local network addresses until the user grants the permission. A blocked connection
 * ends with a time-out, so the app asks before it connects.
 *
 * The page developer.android.com/privacy-and-security/local-network-permission gives no list of the addresses that count.
 * The rule here: the private IPv4 ranges, the link-local ranges, the shared address space of carriers (100.64.0.0/10),
 * the IPv6 unique local range (fc00::/7), and the names that end in `.local`. Loopback does not count.
 */
object LocalNetwork {
    /** The host of an address as the user typed it. An address with no scheme is https (the rule of the core). */
    fun hostOf(address: String): String? {
        val text = address.trim()
        val withScheme = if ("://" in text) text else "https://$text"
        return withScheme.toHttpUrlOrNull()?.host
    }

    /**
     * True when the address leads to the local network. A name is resolved first. The DNS request to a local DNS server
     * is not blocked. This call blocks: run it off the main thread.
     */
    fun addressIsLocal(
        address: String,
        resolve: (String) -> List<InetAddress> = { host -> InetAddress.getAllByName(host).toList() },
    ): Boolean {
        val host = hostOf(address) ?: return false
        if (host.endsWith(".local", ignoreCase = true)) return true
        val resolved = try {
            resolve(host)
        } catch (_: java.io.IOException) {
            return false
        }
        return resolved.any(::isLocal)
    }

    fun isLocal(address: InetAddress): Boolean {
        val b = address.address.map { it.toInt() and 0xFF }
        return when (address) {
            is Inet4Address ->
                b[0] == 10 ||
                    (b[0] == 172 && b[1] in 16..31) ||
                    (b[0] == 192 && b[1] == 168) ||
                    (b[0] == 169 && b[1] == 254) ||
                    (b[0] == 100 && b[1] in 64..127)
            is Inet6Address -> (b[0] and 0xFE) == 0xFC || (b[0] == 0xFE && (b[1] and 0xC0) == 0x80)
            else -> false
        }
    }
}
