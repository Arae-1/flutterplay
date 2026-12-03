// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import android.media.MediaRoute2Info
import android.media.MediaRouter2
import android.media.RouteDiscoveryPreference
import android.media.session.MediaSession
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import local.arae.flutterplay.FlutterplayApplication

/**
 * The audio output that the system routes the media to, and the system output switcher.
 * `MediaRouter2` (API level 30) gives the selected routes of the system controller, with their names.
 * `showSystemOutputSwitcher` (API level 34) opens the switcher of the system; on API level 33 it is a no-op returning false.
 * The variant with the token of the media session (platform version 36.1) is the one that the system prefers: it names the session
 * whose playback the switcher shows. The caller gives the token while the playback service runs.
 */
class OutputDevice(context: Context, private val sessionToken: () -> MediaSession.Token?) {
    private val router = MediaRouter2.getInstance(context)
    private val executor = context.mainExecutor
    private val routeCallback = object : MediaRouter2.RouteCallback() {}
    private val controllerCallback = object : MediaRouter2.ControllerCallback() {
        override fun onControllerUpdated(controller: MediaRouter2.RoutingController) = refresh()
    }

    /** The name of the selected route, for example "Phone speaker". Null while it is not known. */
    val name = mutableStateOf<String?>(null)

    fun start() {
        // A router that has no route callback is not registered in the system: its calls do nothing.
        router.registerRouteCallback(
            executor,
            routeCallback,
            RouteDiscoveryPreference.Builder(listOf(MediaRoute2Info.FEATURE_LIVE_AUDIO), false).build(),
        )
        router.registerControllerCallback(executor, controllerCallback)
        refresh()
    }

    fun stop() {
        router.unregisterControllerCallback(controllerCallback)
        router.unregisterRouteCallback(routeCallback)
    }

    /** Open the output switcher of the system. The result is false when unavailable (API < 34) or when the system ignores the call (the app is in the background). */
    fun showSwitcher(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return false
        val token = sessionToken()
        if (token == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA || Build.VERSION.SDK_INT_FULL < Build.VERSION_CODES_FULL.BAKLAVA_1) {
            return router.showSystemOutputSwitcher()
        }
        return try {
            router.showSystemOutputSwitcher(token)
        } catch (_: IllegalArgumentException) {
            // The token is not valid any more, for example while the service stops.
            router.showSystemOutputSwitcher()
        }
    }

    private fun refresh() {
        name.value = router.systemController.selectedRoutes.firstOrNull()?.name?.toString()
    }
}

/** The output device while the caller is in the composition. */
@Composable
fun rememberOutputDevice(): Pair<State<String?>, () -> Boolean> {
    val context = LocalContext.current
    val device = remember {
        val app = context.applicationContext as FlutterplayApplication
        OutputDevice(context) { app.playbackSessionToken }
    }
    DisposableEffect(device) {
        device.start()
        onDispose { device.stop() }
    }
    return device.name to { device.showSwitcher() }
}
