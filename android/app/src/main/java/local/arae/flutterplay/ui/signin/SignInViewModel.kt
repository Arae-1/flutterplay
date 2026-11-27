// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.signin

import android.Manifest
import android.app.Application
import android.content.pm.PackageManager
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.collectIndexed
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.core.CoreUpdate
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.core.ProblemKind
import local.arae.flutterplay.core.SessionView
import local.arae.flutterplay.core.addressIsValid
import local.arae.flutterplay.core.addressUsesPlainHttp
import local.arae.flutterplay.network.LocalNetwork

/** Why the sign in did not work. The screen shows a text for each case. */
sealed interface SignInError {
    /** The user refused the permission "Nearby devices". */
    data object LocalNetworkDenied : SignInError

    data class Core(val kind: ProblemKind) : SignInError
}

data class SignInUiState(
    val address: String = "",
    val userName: String = "",
    val passwordVisible: Boolean = false,
    /** The address uses HTTP: the screen shows the warning. */
    val showPlainHttpCard: Boolean = false,
    val plainHttpConfirmed: Boolean = false,
    /** A sign in runs. The fields and the button are off. */
    val busy: Boolean = false,
    val canSubmit: Boolean = false,
    val error: SignInError? = null,
    /** The screen shall ask for the permission "Nearby devices" now. */
    val requestLocalNetworkPermission: Boolean = false,
)

/**
 * The state of the sign-in screen. The fields start with the address and the user name of the saved profile.
 * The password stays in memory only. The ViewModel hands it to the core and clears it.
 */
class SignInViewModel(application: Application) : AndroidViewModel(application) {
    private val core = (application as FlutterplayApplication).core

    /** The values that the user typed. `null` means the value of the saved profile. */
    private data class Edits(
        val address: String? = null,
        val userName: String? = null,
        val passwordFilled: Boolean = false,
        val passwordVisible: Boolean = false,
        val plainHttpConfirmed: Boolean = false,
    )

    private enum class Stage { Idle, CheckingNetwork, AskingPermission, Connecting }

    /** The text field of the password. It keeps the text in memory only. */
    val passwordField = TextFieldState()

    private val edits = MutableStateFlow(Edits())
    private val stage = MutableStateFlow(Stage.Idle)

    /** A problem that the user has seen or that is out of date is not shown again. */
    private val errorHidden = MutableStateFlow(false)
    private val permissionDenied = MutableStateFlow(false)
    private var sawConnecting = false

    val state: StateFlow<SignInUiState> = combine(
        edits,
        stage,
        errorHidden,
        permissionDenied,
        core.session,
    ) { edits, stage, errorHidden, permissionDenied, session ->
        val address = edits.address ?: session?.serverUrl.orEmpty()
        val userName = edits.userName ?: session?.userName.orEmpty()
        val plainHttp = address.isNotBlank() && addressUsesPlainHttp(address)
        val busy = stage != Stage.Idle
        SignInUiState(
            address = address,
            userName = userName,
            passwordVisible = edits.passwordVisible,
            showPlainHttpCard = plainHttp,
            plainHttpConfirmed = edits.plainHttpConfirmed,
            busy = busy,
            canSubmit = !busy && addressIsValid(address) && userName.isNotBlank() && edits.passwordFilled &&
                (!plainHttp || edits.plainHttpConfirmed),
            error = when {
                busy || errorHidden -> null
                permissionDenied -> SignInError.LocalNetworkDenied
                else -> session?.problem?.let { SignInError.Core(it.kind) }
            },
            requestLocalNetworkPermission = stage == Stage.AskingPermission,
        )
    }.stateIn(viewModelScope, SharingStarted.Eagerly, SignInUiState())

    init {
        viewModelScope.launch {
            // A change of the password hides an old error. The first value is the empty field.
            snapshotFlow { passwordField.text.length }.collectIndexed { index, length ->
                edits.update { it.copy(passwordFilled = length > 0) }
                if (index > 0) errorHidden.value = true
            }
        }
        viewModelScope.launch {
            // The updates flow keeps each state change. The state flow could skip the short state "connecting".
            core.updates.collect { update ->
                when (update) {
                    is CoreUpdate.Session -> onSession(update.session)
                    // The player and the queue have flows of their own in the core session.
                    else -> Unit
                }
            }
        }
    }

    private fun onSession(session: SessionView) {
        when (session.phase) {
            PhaseView.CONNECTING -> sawConnecting = true
            PhaseView.READY -> finish(clearPassword = true)
            PhaseView.NO_SERVER -> if (stage.value == Stage.Connecting && sawConnecting) finish(clearPassword = false)
        }
    }

    private fun finish(clearPassword: Boolean) {
        sawConnecting = false
        stage.value = Stage.Idle
        if (clearPassword) passwordField.clearText()
    }

    fun onAddressChange(address: String) {
        // Another address needs its own confirmation.
        edits.update { it.copy(address = address, plainHttpConfirmed = false) }
        errorHidden.value = true
    }

    fun onUserNameChange(userName: String) {
        edits.update { it.copy(userName = userName) }
        errorHidden.value = true
    }

    fun onPasswordVisibleChange(visible: Boolean) = edits.update { it.copy(passwordVisible = visible) }

    fun onPlainHttpConfirmedChange(confirmed: Boolean) = edits.update { it.copy(plainHttpConfirmed = confirmed) }

    fun onSignIn() {
        val current = state.value
        if (!current.canSubmit) return
        errorHidden.value = false
        permissionDenied.value = false
        stage.value = Stage.CheckingNetwork
        viewModelScope.launch {
            // The name lookup can take time, so it runs off the main thread.
            val local = withContext(Dispatchers.IO) { LocalNetwork.addressIsLocal(current.address) }
            if (local && !localNetworkGranted()) {
                stage.value = Stage.AskingPermission
            } else {
                connect()
            }
        }
    }

    /** The answer of the system dialog for the permission "Nearby devices". */
    fun onLocalNetworkPermissionResult(granted: Boolean) {
        if (stage.value != Stage.AskingPermission) return
        if (granted) {
            connect()
        } else {
            permissionDenied.value = true
            stage.value = Stage.Idle
        }
    }

    private fun connect() {
        val form = state.value
        sawConnecting = false
        stage.value = Stage.Connecting
        core.signIn(form.address, form.userName, passwordField.text.toString(), form.showPlainHttpCard && form.plainHttpConfirmed)
    }

    private fun localNetworkGranted() = getApplication<Application>()
        .checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED
}
