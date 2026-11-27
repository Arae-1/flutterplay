// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay

import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.ui.common.CoverSource
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.LocalCoverSource
import local.arae.flutterplay.ui.common.LocalReducedMotion
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.LocalStreamQuality
import local.arae.flutterplay.ui.common.coverServerKey
import local.arae.flutterplay.ui.signin.SignInScreen
import local.arae.flutterplay.ui.signin.SignInViewModel
import local.arae.flutterplay.ui.theme.FlutterplayTheme
import local.arae.flutterplay.ui.theme.rememberCurrentCoverPixels

/** Shows the sign-in screen or the app, by the state of the session in the core. */
@Composable
fun FlutterplayRoot() {
    val context = LocalContext.current
    val app = context.applicationContext as FlutterplayApplication
    val reducedMotion = remember(context) {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    val core = app.core
    val settings by app.settings.settings.collectAsStateWithLifecycle()
    val quality by app.streamQuality.collectAsStateWithLifecycle()
    val session by core.session.collectAsStateWithLifecycle()
    val signIn: SignInViewModel = viewModel()
    val signInState by signIn.state.collectAsStateWithLifecycle()
    val serverKey = session.coverServerKey()
    val covers = remember(core, serverKey) { CoverSource(serverKey) { id, size -> core.library.coverUrl(id, size) } }
    // DataStore has not read the file yet: the first frame waits, so the app does not show the default colours first.
    val saved = settings ?: return Box(Modifier.fillMaxSize())
    val cover = rememberCurrentCoverPixels(core, enabled = saved.colorSource == ColorSourceKind.AlbumArt)
    FlutterplayTheme(saved.toThemeSettings(cover)) {
        val phase = session?.phase
        when {
            phase == PhaseView.READY -> CompositionLocalProvider(
                LocalCore provides core,
                LocalCoverSource provides covers,
                LocalReducedMotion provides reducedMotion,
                LocalSettings provides saved,
                LocalStreamQuality provides quality,
            ) {
                FlutterplayApp()
            }
            // The core has not sent a state yet, or it opens the saved session: the sign-in form would flash.
            phase == null || (phase == PhaseView.CONNECTING && !signInState.busy) ->
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface))
            else -> SignInScreen(signIn)
        }
    }
}
