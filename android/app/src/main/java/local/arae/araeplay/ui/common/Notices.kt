// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.common

import android.content.res.Resources
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import kotlinx.coroutines.flow.collectLatest
import local.arae.araeplay.R
import local.arae.araeplay.core.FailureReason
import local.arae.araeplay.core.NoticeView
import local.arae.araeplay.data.CoreSession

/** The text of a message for the user. The core sends no text: it gives the kind of the message and the reason. */
fun NoticeView.text(resources: Resources): String = when (this) {
    is NoticeView.PlaylistFailed ->
        resources.getString(if (reason.unreachable) R.string.notice_playlist_unreachable else R.string.notice_playlist_refused)
    is NoticeView.FavouriteFailed ->
        resources.getString(if (reason.unreachable) R.string.notice_favourite_unreachable else R.string.notice_favourite_refused)
    is NoticeView.RatingFailed ->
        resources.getString(if (reason.unreachable) R.string.notice_rating_unreachable else R.string.notice_rating_refused)
    is NoticeView.SongsAdded -> resources.getQuantityString(
        R.plurals.notice_songs_added,
        count.toInt(),
        count.toInt(),
        name.ifEmpty { resources.getString(R.string.notice_the_playlist) },
    )
    is NoticeView.SongsSkipped -> resources.getQuantityString(R.plurals.notice_songs_skipped, count.toInt(), count.toInt())
    NoticeView.NoSongCanPlay -> resources.getString(R.string.notice_no_song_can_play)
    NoticeView.OfflineNotPossible -> resources.getString(R.string.notice_offline_not_possible)
}

private val FailureReason.unreachable get() = this == FailureReason.UNREACHABLE

/**
 * Shows the messages of the core, one at a time. A new message replaces the one on the screen. The caller places the host at the
 * bottom of the app, above the bar and the pill.
 */
@Composable
fun NoticeHost(core: CoreSession, modifier: Modifier = Modifier) {
    val state = remember { SnackbarHostState() }
    val resources by rememberUpdatedState(LocalResources.current)
    LaunchedEffect(core) {
        core.notices.collectLatest { notice -> state.showSnackbar(notice.text(resources)) }
    }
    SnackbarHost(hostState = state, modifier = modifier)
}
