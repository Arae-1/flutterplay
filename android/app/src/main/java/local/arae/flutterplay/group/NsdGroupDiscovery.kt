// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.group

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.ext.SdkExtensions
import android.util.Log
import androidx.annotation.RequiresExtension
import local.arae.flutterplay.core.DiscoveredServiceSpec
import local.arae.flutterplay.core.DiscoveryBrowseSink
import local.arae.flutterplay.core.DiscoveryPublishSink
import local.arae.flutterplay.core.ForeignDiscoveryBrowser
import local.arae.flutterplay.core.ForeignDiscoveryPublisher
import local.arae.flutterplay.core.TxtEntry
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

private const val TAG = "NsdGroupDiscovery"
private const val SERVICE_TYPE = "_flutterplay._tcp."

/**
 * Publishes the host's `_flutterplay._tcp` service on the local network using Android [NsdManager].
 */
class NsdGroupPublisher(context: Context) : ForeignDiscoveryPublisher {
    private val nsd = context.applicationContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val lock = Any()

    @Volatile
    private var sink: DiscoveryPublishSink? = null

    private var registrationListener: NsdManager.RegistrationListener? = null
    private var currentName: String = ""
    private var currentPort: Int = 0

    override fun attach(sink: DiscoveryPublishSink) {
        this.sink = sink
    }

    override fun publish(instanceName: String, port: UShort, txt: List<TxtEntry>) {
        val manager = nsd ?: run {
            sink?.onPublished(false)
            return
        }
        synchronized(lock) {
            unregisterLocked(manager)
            currentName = instanceName
            currentPort = port.toInt()
            registerLocked(manager, instanceName, port.toInt(), txt)
        }
    }

    override fun setText(txt: List<TxtEntry>) {
        val manager = nsd ?: return
        synchronized(lock) {
            if (currentPort <= 0 || currentName.isEmpty()) return
            unregisterLocked(manager)
            registerLocked(manager, currentName, currentPort, txt)
        }
    }

    override fun stop() {
        val manager = nsd ?: return
        synchronized(lock) {
            currentName = ""
            currentPort = 0
            unregisterLocked(manager)
        }
    }

    private fun registerLocked(manager: NsdManager, name: String, port: Int, txt: List<TxtEntry>) {
        val info = NsdServiceInfo().apply {
            serviceName = name
            serviceType = SERVICE_TYPE
            setPort(port)
            for (entry in txt) {
                setAttribute(entry.key, entry.value.decodeToString())
            }
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(serviceInfo: NsdServiceInfo) {
                sink?.onPublished(true)
            }

            override fun onRegistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "NSD registration failed: $errorCode")
                sink?.onPublished(false)
            }

            override fun onServiceUnregistered(serviceInfo: NsdServiceInfo) = Unit

            override fun onUnregistrationFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "NSD unregistration failed: $errorCode")
            }
        }
        registrationListener = listener
        runCatching {
            manager.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure { err ->
            Log.w(TAG, "Failed to register NSD service", err)
            registrationListener = null
            sink?.onPublished(false)
        }
    }

    private fun unregisterLocked(manager: NsdManager) {
        val listener = registrationListener ?: return
        registrationListener = null
        runCatching { manager.unregisterService(listener) }
    }
}

/**
 * Browses `_flutterplay._tcp` services on the local network using Android [NsdManager]
 * and holds a [WifiManager.MulticastLock] only while browsing is active.
 */
class NsdGroupBrowser(context: Context) : ForeignDiscoveryBrowser {
    private val appContext = context.applicationContext
    private val nsd = appContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val wifi = appContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
    private val executor = Executors.newSingleThreadExecutor()
    private val lock = Any()

    @Volatile
    private var sink: DiscoveryBrowseSink? = null

    private var discoveryListener: NsdManager.DiscoveryListener? = null
    private var multicastLock: WifiManager.MulticastLock? = null
    private val infoCallbacks = ConcurrentHashMap<String, Any>()

    override fun attach(sink: DiscoveryBrowseSink) {
        this.sink = sink
    }

    override fun start(): Boolean {
        val manager = nsd ?: return false
        synchronized(lock) {
            if (discoveryListener != null) return true
            acquireMulticastLockLocked()
            val listener = object : NsdManager.DiscoveryListener {
                override fun onDiscoveryStarted(regType: String) = Unit

                override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                    val key = serviceKey(serviceInfo)
                    if (supportsServiceInfoCallback()) {
                        registerServiceInfoCallback(manager, serviceInfo, key)
                    } else {
                        resolveLegacy(manager, serviceInfo, key)
                    }
                }

                override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                    val key = serviceKey(serviceInfo)
                    if (supportsServiceInfoCallback()) {
                        unregisterServiceInfoCallback(manager, key)
                    }
                    sink?.onRemoved(key)
                }

                override fun onDiscoveryStopped(serviceType: String) = Unit

                override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                    Log.w(TAG, "NSD start discovery failed: $errorCode")
                    stop()
                }

                override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {
                    Log.w(TAG, "NSD stop discovery failed: $errorCode")
                }
            }
            discoveryListener = listener
            val started = runCatching {
                manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
                true
            }.getOrElse { err ->
                Log.w(TAG, "Failed to start NSD discovery", err)
                discoveryListener = null
                releaseMulticastLockLocked()
                false
            }
            return started
        }
    }

    override fun stop() {
        val manager = nsd
        synchronized(lock) {
            val listener = discoveryListener
            discoveryListener = null
            if (manager != null && listener != null) {
                runCatching { manager.stopServiceDiscovery(listener) }
            }
            if (supportsServiceInfoCallback() && manager != null) {
                for (key in infoCallbacks.keys.toList()) {
                    unregisterServiceInfoCallback(manager, key)
                }
            }
            infoCallbacks.clear()
            releaseMulticastLockLocked()
        }
    }

    private fun supportsServiceInfoCallback(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE ||
            (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                SdkExtensions.getExtensionVersion(Build.VERSION_CODES.TIRAMISU) >= 7)

    @RequiresExtension(extension = Build.VERSION_CODES.TIRAMISU, version = 7)
    private fun registerServiceInfoCallback(manager: NsdManager, serviceInfo: NsdServiceInfo, key: String) {
        if (infoCallbacks.containsKey(key)) return
        val callback = object : NsdManager.ServiceInfoCallback {
            override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) {
                infoCallbacks.remove(key)
            }

            override fun onServiceUpdated(updated: NsdServiceInfo) {
                val addresses = updated.hostAddresses.mapNotNull { it.hostAddress }
                sink?.onResolved(toSpec(key, updated, addresses))
            }

            override fun onServiceLost() {
                sink?.onRemoved(key)
            }

            override fun onServiceInfoCallbackUnregistered() {
                infoCallbacks.remove(key)
            }
        }
        infoCallbacks[key] = callback
        runCatching {
            manager.registerServiceInfoCallback(serviceInfo, executor, callback)
        }.onFailure {
            infoCallbacks.remove(key)
        }
    }

    @RequiresExtension(extension = Build.VERSION_CODES.TIRAMISU, version = 7)
    private fun unregisterServiceInfoCallback(manager: NsdManager, key: String) {
        val cb = infoCallbacks.remove(key) as? NsdManager.ServiceInfoCallback ?: return
        runCatching { manager.unregisterServiceInfoCallback(cb) }
    }

    @Suppress("DEPRECATION")
    private fun resolveLegacy(manager: NsdManager, serviceInfo: NsdServiceInfo, key: String) {
        val listener = object : NsdManager.ResolveListener {
            override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "NSD resolve failed for $key: $errorCode")
            }

            override fun onServiceResolved(resolved: NsdServiceInfo) {
                val address = resolved.host?.hostAddress
                val addresses = if (address != null) listOf(address) else emptyList()
                sink?.onResolved(toSpec(key, resolved, addresses))
            }
        }
        runCatching {
            manager.resolveService(serviceInfo, listener)
        }.onFailure { err ->
            Log.w(TAG, "Failed to resolve NSD service $key", err)
        }
    }

    private fun toSpec(key: String, info: NsdServiceInfo, addresses: List<String>): DiscoveredServiceSpec {
        val txt = info.attributes.entries.map { (k, v) ->
            TxtEntry(key = k, value = v ?: ByteArray(0))
        }
        return DiscoveredServiceSpec(
            key = key,
            hostName = info.serviceName ?: "",
            addresses = addresses,
            port = info.port.coerceIn(0, 65535).toUShort(),
            txt = txt,
        )
    }

    private fun acquireMulticastLockLocked() {
        if (multicastLock?.isHeld == true) return
        runCatching {
            wifi?.createMulticastLock("flutterplay-group-discovery")?.apply {
                setReferenceCounted(false)
                acquire()
                multicastLock = this
            }
        }
    }

    private fun releaseMulticastLockLocked() {
        runCatching {
            multicastLock?.let { if (it.isHeld) it.release() }
        }
        multicastLock = null
    }

    private fun serviceKey(info: NsdServiceInfo): String =
        "${info.serviceName}.${info.serviceType}"
}
