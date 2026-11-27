// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import androidx.annotation.VisibleForTesting
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

/**
 * Tells if the default network of the app is metered, which means that it can cost the user data.
 *
 * The rule is the capability `NET_CAPABILITY_NOT_METERED` of the default network: a network without it is metered. This is the
 * signal of the system for the question "does this network have a data limit", so it covers mobile data, a Wi-Fi network that the
 * user marked as metered (a hotspot), and a roaming network. Wi-Fi, Ethernet, and the other networks without a limit are not metered.
 * The value is true until the system has told the state of a network, so an unknown network never uses more data than the user allowed.
 *
 * The callback of the system lives as long as the application.
 */
class NetworkMeter(context: Context, scope: CoroutineScope) {
    private val system = MutableStateFlow(true)
    private val forced = MutableStateFlow<Boolean?>(null)
    private val connectedState = MutableStateFlow(false)

    private val returnEvents = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val lostEvents = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** One event each time the system has a default network (after a time with none, or a new one). The app asks the core to probe the server then. */
    val returned: SharedFlow<Unit> = returnEvents.asSharedFlow()

    /** One event each time the system loses its default network. The app switches to automatic offline mode immediately. */
    val lost: SharedFlow<Unit> = lostEvents.asSharedFlow()

    /** True while the system reports an active default network. */
    val connected: StateFlow<Boolean> = connectedState.asStateFlow()

    /** True while the default network is metered. It changes when the default network or its capabilities change. */
    val metered: StateFlow<Boolean>

    init {
        val manager = context.applicationContext.getSystemService(ConnectivityManager::class.java)
        connectedState.value = manager.activeNetwork != null
        // The first value, before the callback runs. The callback of the system sends the same state right after its registration.
        manager.getNetworkCapabilities(manager.activeNetwork)?.let { system.value = it.isMetered() }
        manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                connectedState.value = true
                returnEvents.tryEmit(Unit)
            }

            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                system.value = capabilities.isMetered()
            }

            override fun onLost(network: Network) {
                connectedState.value = false
                lostEvents.tryEmit(Unit)
            }
        })
        metered = combine(system, forced) { network, test -> test ?: network }.stateIn(scope, SharingStarted.Eagerly, system.value)
    }

    /** The test seam: the same event as a default network that becomes available. */
    @VisibleForTesting
    fun emitReturned() {
        connectedState.value = true
        returnEvents.tryEmit(Unit)
    }

    /** The test seam: the same event as losing the default network. */
    @VisibleForTesting
    fun emitLost() {
        connectedState.value = false
        lostEvents.tryEmit(Unit)
    }

    /** The test seam: a value here replaces the state of the system, and null gives the state of the system back. */
    @VisibleForTesting
    fun forceMetered(value: Boolean?) {
        forced.value = value
    }

    private fun NetworkCapabilities.isMetered(): Boolean = !hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
}
