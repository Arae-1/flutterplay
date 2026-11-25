// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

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
import local.arae.araeplay.core.PhaseView
import local.arae.araeplay.ui.common.CoverSource
import local.arae.araeplay.ui.common.LocalCore
import local.arae.araeplay.ui.common.LocalCoverSource
import local.arae.araeplay.ui.common.coverServerKey
import local.arae.araeplay.ui.signin.SignInScreen
import local.arae.araeplay.ui.signin.SignInViewModel
import local.arae.araeplay.ui.theme.AraeplayTheme

/** Shows the sign-in screen or the app, by the state of the session in the core. */
@Composable
fun AraeplayRoot(input: ShellInput) {
    val core = (LocalContext.current.applicationContext as AraeplayApplication).core
    val session by core.session.collectAsStateWithLifecycle()
    val signIn: SignInViewModel = viewModel()
    val signInState by signIn.state.collectAsStateWithLifecycle()
    val serverKey = session.coverServerKey()
    val covers = remember(core, serverKey) { CoverSource(serverKey) { id, size -> core.library.coverUrl(id, size) } }
    AraeplayTheme(input.theme) {
        val phase = session?.phase
        when {
            phase == PhaseView.READY -> CompositionLocalProvider(LocalCore provides core, LocalCoverSource provides covers) {
                AraeplayApp(input)
            }
            // The core has not sent a state yet, or it opens the saved session: the sign-in form would flash.
            phase == null || (phase == PhaseView.CONNECTING && !signInState.busy) ->
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface))
            else -> SignInScreen(signIn)
        }
    }
}
