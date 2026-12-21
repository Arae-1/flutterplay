// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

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
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.FailureReason
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.PinFailReason
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.CoreSession

/**
 * The text of a message for the user. The core sends no text: it gives the kind of the message and the reason.
 * [itemName] is the name of the item of a failed pin. The core does not send it: the app looks it up.
 */
fun NoticeView.text(resources: Resources, itemName: String = ""): String = when (this) {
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
    is NoticeView.SmartPlaylistUpdated -> resources.getString(
        R.string.notice_smart_playlist_updated,
        name.ifEmpty { resources.getString(R.string.notice_the_playlist) },
    )
    is NoticeView.SongsSkipped -> resources.getQuantityString(R.plurals.notice_songs_skipped, count.toInt(), count.toInt())
    NoticeView.NoSongCanPlay -> resources.getString(R.string.notice_no_song_can_play)
    NoticeView.OfflineNotPossible -> resources.getString(R.string.notice_offline_not_possible)
    is NoticeView.PinFailed -> resources.getString(
        when (reason) {
            PinFailReason.UNREACHABLE, PinFailReason.NO_SERVER -> R.string.notice_pin_unreachable
            PinFailReason.NOT_FOUND -> R.string.notice_pin_not_found
            PinFailReason.SERVER_REFUSED -> R.string.notice_pin_refused
            PinFailReason.STORAGE -> R.string.notice_pin_storage
            PinFailReason.OVER_LIMIT -> R.string.notice_pin_over_limit
        },
        if (itemName.isEmpty()) resources.getString(R.string.notice_the_item) else resources.getString(R.string.notice_item_name, itemName),
    )
    is NoticeView.RedownloadQueued -> resources.getQuantityString(R.plurals.notice_redownload_queued, count.toInt(), count.toInt())
    NoticeView.RedownloadNothingToDo -> resources.getString(R.string.notice_redownload_nothing)
    NoticeView.RedownloadFailed -> resources.getString(R.string.notice_redownload_failed)
    NoticeView.GoOnlineFailed -> resources.getString(R.string.notice_go_online_failed)
    NoticeView.NoSimilarSongs -> resources.getString(R.string.notice_no_similar_songs)
    NoticeView.SimilarFailed -> resources.getString(R.string.notice_similar_failed)
    NoticeView.BookmarkSaved -> resources.getString(R.string.notice_bookmark_saved)
    NoticeView.BookmarkDeleted -> resources.getString(R.string.notice_bookmark_deleted)
    is NoticeView.BookmarkFailed ->
        resources.getString(if (reason.unreachable) R.string.notice_bookmark_unreachable else R.string.notice_bookmark_refused)
    NoticeView.RadioStationCreated -> resources.getString(R.string.notice_radio_created)
    NoticeView.RadioStationUpdated -> resources.getString(R.string.notice_radio_updated)
    NoticeView.RadioStationDeleted -> resources.getString(R.string.notice_radio_deleted)
    is NoticeView.RadioStationFailed ->
        resources.getString(if (reason.unreachable) R.string.notice_radio_unreachable else R.string.notice_radio_refused)
    NoticeView.RadioAddressInvalid -> resources.getString(R.string.notice_radio_address_invalid)
    NoticeView.RadioInputInvalid -> resources.getString(R.string.notice_radio_input_invalid)
    NoticeView.RadioHomePageInvalid -> resources.getString(R.string.notice_radio_homepage_invalid)
    NoticeView.NotAvailableInGroup -> resources.getString(R.string.notice_not_available_in_group)
    NoticeView.HostControlsGroup -> resources.getString(R.string.group_refused_not_allowed)
}

/** The name of the item of a failed pin, from the library cache. Empty when the cache has no name. */
private suspend fun CoreSession.pinName(kind: PinKindView, id: String): String = runCatching {
    when (kind) {
        PinKindView.ALBUM -> library.album(id)?.name
        PinKindView.PLAYLIST -> library.playlist(id)?.name
        PinKindView.SONG -> null
    }
}.getOrNull().orEmpty()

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
        launch {
            core.notices.collectLatest { notice ->
                val name = (notice as? NoticeView.PinFailed)?.let { core.pinName(it.kind, it.id) }.orEmpty()
                state.currentSnackbarData?.dismiss()
                state.showSnackbar(notice.text(resources, name))
            }
        }
        launch {
            core.messages.collectLatest { message ->
                state.currentSnackbarData?.dismiss()
                state.showSnackbar(message)
            }
        }
    }
    SnackbarHost(hostState = state, modifier = modifier)
}
