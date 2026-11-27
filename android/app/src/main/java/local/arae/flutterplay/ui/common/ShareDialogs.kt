// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.R
import local.arae.flutterplay.core.DecodedShareCode
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.ShareApplyMode
import local.arae.flutterplay.core.ShareCodeException
import local.arae.flutterplay.core.ShareLookupView
import local.arae.flutterplay.core.decodeShareCode
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.player.NameDialog

private const val MaxShareFileBytes = 2 * 1024 * 1024

object ShareDialogTags {
    const val ExportDialog = "share-export-dialog"
    const val ImportDialog = "share-import-dialog"
    const val ImportField = "share-import-field"
}

/** Dialog for exporting a queue or playlist code via Android share sheet, clipboard, or a text file. */
@Composable
fun ShareCodeDialog(
    title: String,
    code: String,
    defaultFileName: String,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val savedMessage = stringResource(R.string.share_saved_file)
    val saveFailedMessage = stringResource(R.string.share_save_failed)
    val copiedMessage = stringResource(R.string.share_copied)
    val shareTitle = title

    val createFileLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("text/plain"),
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val ok = withContext(Dispatchers.IO) { writeShareFile(context, uri, code) }
            Toast.makeText(context, if (ok) savedMessage else saveFailedMessage, Toast.LENGTH_SHORT).show()
            if (ok) onDismiss()
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.testTag(ShareDialogTags.ExportDialog),
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    text = code,
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    FilledTonalButton(
                        onClick = {
                            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                type = "text/plain"
                                putExtra(Intent.EXTRA_TEXT, code)
                            }
                            context.startActivity(Intent.createChooser(sendIntent, shareTitle))
                            onDismiss()
                        },
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_send)) }

                    FilledTonalButton(
                        onClick = {
                            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                            clipboard.setPrimaryClip(ClipData.newPlainText(shareTitle, code))
                            Toast.makeText(context, copiedMessage, Toast.LENGTH_SHORT).show()
                            onDismiss()
                        },
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_copy_code)) }

                    FilledTonalButton(
                        onClick = { createFileLauncher.launch(defaultFileName) },
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_save_file)) }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

/** Dialog for importing a queue or playlist code from pasted text, a text file, or an incoming share intent. */
@Composable
fun ShareImportDialog(
    core: CoreSession,
    title: String,
    initialText: String = "",
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val offline by core.offline.collectAsStateWithLifecycle()
    val isOffline = offline.kind != OfflineKindView.ONLINE

    var codeText by remember(initialText) { mutableStateOf(initialText) }
    var fileReadError by remember { mutableStateOf<ShareCodeException?>(null) }

    val parsed = remember(codeText) { parseShareCodeInput(codeText) }
    val decoded = parsed.decoded
    val decodeError = fileReadError ?: parsed.error

    var lookup by remember { mutableStateOf<ShareLookupView?>(null) }
    var lookupLoading by remember { mutableStateOf(false) }
    var lookupError by remember { mutableStateOf<String?>(null) }
    var applying by remember { mutableStateOf(false) }
    var namingPlaylist by remember { mutableStateOf(false) }

    LaunchedEffect(decoded, isOffline) {
        lookup = null
        lookupError = null
        if (decoded == null || isOffline) {
            lookupLoading = false
            return@LaunchedEffect
        }
        lookupLoading = true
        runCatching { core.library.shareLookup(decoded.ids) }
            .onSuccess { lookup = it }
            .onFailure { lookupError = it.message ?: context.getString(R.string.error_unreachable) }
        lookupLoading = false
    }

    val openFileLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val result = withContext(Dispatchers.IO) { readShareFile(context, uri) }
            result.onSuccess { text ->
                fileReadError = null
                codeText = text
            }.onFailure { err ->
                fileReadError = if (err is ShareFileTooLargeException) {
                    ShareCodeException.TooLarge()
                } else {
                    ShareCodeException.Unreadable()
                }
            }
        }
    }

    fun applySongs(mode: ShareApplyMode) {
        val ids = decoded?.ids ?: return
        if (applying || isOffline) return
        applying = true
        scope.launch {
            runCatching { core.library.applySharedSongs(ids, mode) }
                .onSuccess { onDismiss() }
                .onFailure {
                    applying = false
                    lookupError = it.message ?: context.getString(R.string.error_unreachable)
                }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.testTag(ShareDialogTags.ImportDialog),
        title = { Text(title) },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedTextField(
                    value = codeText,
                    onValueChange = {
                        fileReadError = null
                        codeText = it
                    },
                    label = { Text(stringResource(R.string.share_code_label)) },
                    maxLines = 4,
                    modifier = Modifier.fillMaxWidth().testTag(ShareDialogTags.ImportField),
                )

                TextButton(
                    onClick = { openFileLauncher.launch(arrayOf("text/plain", "*/*")) },
                    shapes = ButtonDefaults.shapes(),
                ) {
                    Text(stringResource(R.string.share_load_file))
                }

                if (decodeError != null) {
                    Text(
                        text = shareErrorText(decodeError),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                } else if (decoded != null) {
                    if (decoded.name.isNotEmpty()) {
                        Text(
                            text = stringResource(R.string.share_playlist_name_label, decoded.name),
                            style = MaterialTheme.typography.titleSmall,
                        )
                    }
                    when {
                        isOffline -> Text(
                            text = stringResource(R.string.share_offline_disabled),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        lookupLoading -> Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                            Text(
                                text = stringResource(R.string.share_checking_songs),
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        }
                        lookupError != null -> Text(
                            text = lookupError.orEmpty(),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.error,
                        )
                        lookup != null -> {
                            val currentLookup = lookup!!
                            val foundCount = currentLookup.found.size
                            val missingCount = currentLookup.missingCount.toInt()
                            if (foundCount == 0) {
                                Text(
                                    text = stringResource(R.string.share_none_found),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            } else {
                                Text(
                                    text = stringResource(R.string.share_found_songs, countText(R.plurals.count_songs, foundCount)),
                                    style = MaterialTheme.typography.bodyMedium,
                                )
                                if (missingCount > 0) {
                                    Text(
                                        text = stringResource(R.string.share_missing_songs, missingCount),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }

                val canApply = !isOffline && !applying && !lookupLoading && (lookup?.found?.isNotEmpty() == true)
                Spacer(Modifier.height(2.dp))
                Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
                    FilledTonalButton(
                        onClick = { applySongs(ShareApplyMode.ReplaceAndPlay) },
                        enabled = canApply,
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_play_now)) }

                    FilledTonalButton(
                        onClick = { applySongs(ShareApplyMode.PlayNext) },
                        enabled = canApply,
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_play_next)) }

                    FilledTonalButton(
                        onClick = { applySongs(ShareApplyMode.Append) },
                        enabled = canApply,
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_add_to_queue)) }

                    FilledTonalButton(
                        onClick = { namingPlaylist = true },
                        enabled = canApply,
                        shapes = ButtonDefaults.shapes(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.share_save_as_playlist)) }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )

    if (namingPlaylist) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            initial = decoded?.name.orEmpty(),
            onCancel = { namingPlaylist = false },
            onConfirm = { name ->
                namingPlaylist = false
                applySongs(ShareApplyMode.CreatePlaylist(name))
            },
        )
    }
}

internal data class ParsedShareInput(
    val decoded: DecodedShareCode? = null,
    val error: ShareCodeException? = null,
)

internal fun parseShareCodeInput(text: String): ParsedShareInput {
    if (text.isBlank()) return ParsedShareInput()
    return try {
        ParsedShareInput(decoded = decodeShareCode(text))
    } catch (e: ShareCodeException) {
        ParsedShareInput(error = e)
    }
}

@Composable
private fun shareErrorText(error: ShareCodeException): String = when (error) {
    is ShareCodeException.NotACode -> stringResource(R.string.share_error_not_a_code)
    is ShareCodeException.NewerVersion -> stringResource(R.string.share_error_newer_version)
    is ShareCodeException.Damaged -> stringResource(R.string.share_error_damaged)
    is ShareCodeException.TooLarge -> stringResource(R.string.share_error_too_large)
    is ShareCodeException.NoSongs -> stringResource(R.string.share_error_no_songs)
    is ShareCodeException.InvalidId -> stringResource(R.string.share_error_invalid_id)
    is ShareCodeException.Unreadable -> stringResource(R.string.share_error_unreadable)
}

private fun writeShareFile(context: Context, uri: Uri, code: String): Boolean = runCatching {
    context.contentResolver.openOutputStream(uri)?.bufferedWriter()?.use { writer ->
        writer.write(code)
        writer.newLine()
    } ?: return false
    true
}.getOrDefault(false)

private class ShareFileTooLargeException : Exception()

private fun readShareFile(context: Context, uri: Uri): Result<String> = runCatching {
    val stream = context.contentResolver.openInputStream(uri) ?: error("Cannot open stream")
    stream.use { input ->
        val buffer = ByteArray(MaxShareFileBytes + 1)
        var total = 0
        while (total < buffer.size) {
            val read = input.read(buffer, total, buffer.size - total)
            if (read <= 0) break
            total += read
        }
        if (total > MaxShareFileBytes) throw ShareFileTooLargeException()
        String(buffer, 0, total, Charsets.UTF_8)
    }
}
