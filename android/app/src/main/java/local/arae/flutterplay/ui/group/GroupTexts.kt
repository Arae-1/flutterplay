// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.group

import android.content.res.Resources
import local.arae.flutterplay.R
import local.arae.flutterplay.core.GroupCommandResultKind
import local.arae.flutterplay.core.GroupErrorKind
import local.arae.flutterplay.core.GroupEventView
import local.arae.flutterplay.core.GroupModeView

fun GroupModeView.label(resources: Resources): String = resources.getString(
    when (this) {
        GroupModeView.EQUAL -> R.string.group_mode_equal
        GroupModeView.HOST_CONTROL -> R.string.group_mode_host_controls
    },
)

fun GroupErrorKind.joinMessage(resources: Resources): String = resources.getString(
    when (this) {
        GroupErrorKind.WRONG_KEY -> R.string.group_error_wrong_key
        GroupErrorKind.HOST_FULL -> R.string.group_error_host_full
        GroupErrorKind.HANDSHAKE_TIMEOUT -> R.string.group_error_handshake_timeout
        GroupErrorKind.VERSION_MISMATCH -> R.string.group_error_version_mismatch
        GroupErrorKind.HOST_BUSY -> R.string.group_error_host_busy
        GroupErrorKind.JOIN_CLOSED -> R.string.group_error_join_closed
        GroupErrorKind.HOST_UNREACHABLE -> R.string.group_error_host_unreachable
        GroupErrorKind.HANDSHAKE_FAILED,
        GroupErrorKind.NONE,
        GroupErrorKind.KICKED,
        GroupErrorKind.SESSION_ENDED,
        GroupErrorKind.CONNECTION_LOST,
        -> R.string.group_error_handshake_failed
    },
)

fun GroupCommandResultKind.refusedMessage(resources: Resources, winnerName: String): String {
    val winner = winnerName.ifBlank { resources.getString(R.string.group_another_member) }
    return when (this) {
        GroupCommandResultKind.OK -> ""
        GroupCommandResultKind.NOT_ALLOWED -> resources.getString(R.string.group_refused_not_allowed)
        GroupCommandResultKind.ITEM_GONE -> resources.getString(R.string.group_refused_item_gone)
        GroupCommandResultKind.SUGGESTION_GONE -> resources.getString(R.string.group_refused_suggestion_gone)
        GroupCommandResultKind.NOT_OWNER -> resources.getString(R.string.group_refused_not_owner)
        GroupCommandResultKind.INVALID -> resources.getString(R.string.group_refused_invalid)
        GroupCommandResultKind.LIMIT_REACHED -> resources.getString(R.string.group_refused_limit_reached)
        GroupCommandResultKind.NOTHING_TO_PLAY -> resources.getString(R.string.group_refused_nothing_to_play)
        GroupCommandResultKind.WRONG_MODE -> resources.getString(R.string.group_refused_wrong_mode)
        GroupCommandResultKind.NOT_MEMBER -> resources.getString(R.string.group_refused_not_member)
        GroupCommandResultKind.STALE -> resources.getString(R.string.group_refused_stale, winner)
        GroupCommandResultKind.PLAY_WINS -> resources.getString(R.string.group_refused_play_wins, winner)
        GroupCommandResultKind.SEEK_TAKEN -> resources.getString(R.string.group_refused_seek_taken, winner)
    }
}

fun GroupEventView.snackbarMessage(resources: Resources): String? = when (this) {
    GroupEventView.Reconnected -> resources.getString(R.string.group_reconnected)
    is GroupEventView.MemberJoined -> resources.getString(R.string.group_member_joined, name)
    is GroupEventView.MemberLeft -> resources.getString(R.string.group_member_left, name)
    is GroupEventView.CommandRefused -> reason.refusedMessage(resources, winnerName)
    is GroupEventView.SongSkippedLocally -> resources.getString(R.string.group_song_skipped_locally, title)
    GroupEventView.Unavailable -> resources.getString(R.string.group_offline_snackbar)
    is GroupEventView.Suggested -> resources.getString(R.string.group_suggested_count, count.toInt())
    else -> null
}

/** Trim control/format characters and cap at 250 UTF-16 code units per GROUP_LISTENING_DESIGN.md section 3.4 & 10. */
fun sanitizeGroupNameInput(input: String): String {
    val cleaned = buildString(input.length) {
        for (ch in input) {
            val type = Character.getType(ch)
            if (type != Character.CONTROL.toInt() && type != Character.FORMAT.toInt()) {
                append(ch)
            }
        }
    }
    return if (cleaned.length <= 250) cleaned else cleaned.substring(0, 250)
}
