// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.signin

import local.arae.araeplay.ui.common.PressShapes
import local.arae.araeplay.ui.common.PressToggleSurface
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.IconButtonDefaults
import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import local.arae.araeplay.R
import local.arae.araeplay.core.ProblemKind

/** The sign-in screen (ANDROID_DESIGN.md, section 7.1). */
@Composable
fun SignInScreen(viewModel: SignInViewModel = viewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
        viewModel::onLocalNetworkPermissionResult,
    )
    LaunchedEffect(state.requestLocalNetworkPermission) {
        if (state.requestLocalNetworkPermission) permissionLauncher.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
    }
    SignInContent(
        state = state,
        onAddressChange = viewModel::onAddressChange,
        onUserNameChange = viewModel::onUserNameChange,
        passwordField = viewModel.passwordField,
        onPasswordVisibleChange = viewModel::onPasswordVisibleChange,
        onPlainHttpConfirmedChange = viewModel::onPlainHttpConfirmedChange,
        onSignIn = viewModel::onSignIn,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SignInContent(
    state: SignInUiState,
    onAddressChange: (String) -> Unit,
    onUserNameChange: (String) -> Unit,
    passwordField: TextFieldState,
    onPasswordVisibleChange: (Boolean) -> Unit,
    onPlainHttpConfirmedChange: (Boolean) -> Unit,
    onSignIn: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.surface)
            .safeDrawingPadding()
            .imePadding(),
    ) {
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(88.dp)
                    .background(MaterialTheme.colorScheme.primary, MaterialShapes.Cookie9Sided.toShape()),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_queue_music),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimary,
                    modifier = Modifier.size(40.dp),
                )
            }
            Spacer(Modifier.height(8.dp))
            Column {
                Text(
                    text = stringResource(R.string.app_name),
                    style = MaterialTheme.typography.displaySmall,
                    fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = stringResource(R.string.sign_in_subtitle),
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.height(8.dp))
            OutlinedTextField(
                value = state.address,
                onValueChange = onAddressChange,
                label = { Text(stringResource(R.string.sign_in_address)) },
                singleLine = true,
                enabled = !state.busy,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = state.userName,
                onValueChange = onUserNameChange,
                label = { Text(stringResource(R.string.sign_in_user)) },
                singleLine = true,
                enabled = !state.busy,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                modifier = Modifier.fillMaxWidth().semantics { contentType = ContentType.Username },
            )
            OutlinedSecureTextField(
                state = passwordField,
                label = { Text(stringResource(R.string.sign_in_password)) },
                enabled = !state.busy,
                textObfuscationMode = if (state.passwordVisible) TextObfuscationMode.Visible else TextObfuscationMode.Hidden,
                trailingIcon = {
                    IconButton(onClick = { onPasswordVisibleChange(!state.passwordVisible) }, shapes = IconButtonDefaults.shapes()) {
                        Icon(
                            painter = painterResource(
                                if (state.passwordVisible) R.drawable.ic_visibility_off else R.drawable.ic_visibility,
                            ),
                            contentDescription = stringResource(
                                if (state.passwordVisible) R.string.sign_in_hide_password else R.string.sign_in_show_password,
                            ),
                        )
                    }
                },
                modifier = Modifier.fillMaxWidth().semantics { contentType = ContentType.Password },
            )
            state.error?.let { error ->
                Text(
                    text = stringResource(error.messageResource()),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
            if (state.showPlainHttpCard) {
                PlainHttpCard(
                    confirmed = state.plainHttpConfirmed,
                    enabled = !state.busy,
                    onConfirmedChange = onPlainHttpConfirmedChange,
                )
            }
            Button(
                onClick = onSignIn,
                shapes = ButtonDefaults.shapes(),
                enabled = state.canSubmit,
                modifier = Modifier.fillMaxWidth().height(56.dp),
            ) {
                if (state.busy) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(24.dp),
                        strokeWidth = 2.dp,
                        color = LocalContentColor.current,
                    )
                } else {
                    Text(text = stringResource(R.string.sign_in_action), style = MaterialTheme.typography.titleMedium)
                }
            }
        }
    }
}

@Composable
private fun PlainHttpCard(confirmed: Boolean, enabled: Boolean, onConfirmedChange: (Boolean) -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        contentColor = MaterialTheme.colorScheme.onErrorContainer,
        shape = MaterialTheme.shapes.extraLarge,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(modifier = Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Icon(
                painter = painterResource(R.drawable.ic_warning),
                contentDescription = null,
                modifier = Modifier.padding(top = 2.dp).size(28.dp),
            )
            Column {
                Text(
                    text = stringResource(R.string.plain_http_title),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                Text(text = stringResource(R.string.plain_http_text), style = MaterialTheme.typography.bodyLarge)
                PressToggleSurface(
                    checked = confirmed,
                    onCheckedChange = onConfirmedChange,
                    role = Role.Checkbox,
                    shapes = PressShapes(16.dp, 10.dp),
                    enabled = enabled,
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = confirmed, onCheckedChange = null, enabled = enabled)
                        Spacer(Modifier.width(8.dp))
                        Text(text = stringResource(R.string.plain_http_confirm), style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        }
    }
}

@StringRes
private fun SignInError.messageResource(): Int = when (this) {
    SignInError.LocalNetworkDenied -> R.string.error_local_network
    is SignInError.Core -> when (kind) {
        ProblemKind.INVALID_ADDRESS -> R.string.error_invalid_address
        ProblemKind.PASSWORD_MISSING -> R.string.error_password_missing
        ProblemKind.WRONG_CREDENTIALS -> R.string.error_wrong_credentials
        ProblemKind.UNREACHABLE -> R.string.error_unreachable
        ProblemKind.CERTIFICATE_NOT_TRUSTED -> R.string.error_certificate
        ProblemKind.NOT_TLS -> R.string.error_not_tls
        ProblemKind.NEEDS_TLS -> R.string.error_needs_tls
        ProblemKind.TLS_FAILED -> R.string.error_tls_failed
        ProblemKind.UNUSABLE_ANSWER -> R.string.error_unusable_answer
        ProblemKind.PASSWORD_NOT_AVAILABLE -> R.string.error_password_not_available
        ProblemKind.INTERNAL -> R.string.error_internal
    }
}
