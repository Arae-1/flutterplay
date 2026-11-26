// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.downloads

import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import local.arae.araeplay.R
import local.arae.araeplay.ui.common.ConfirmDialog
import local.arae.araeplay.ui.common.LocalCore

/** The dialog "Download all again" (OFFLINE_DESIGN.md, section 4.4). The answer of the core comes as a message. */
@Composable
fun RedownloadDialog(onDismiss: () -> Unit) {
    val core = LocalCore.current
    ConfirmDialog(
        title = stringResource(R.string.redownload_title),
        text = stringResource(R.string.redownload_text),
        confirmLabel = stringResource(R.string.redownload_confirm),
        onConfirm = core.library::redownloadAll,
        onDismiss = onDismiss,
        confirmModifier = Modifier.testTag(DownloadsTags.AgainConfirm),
    )
}
