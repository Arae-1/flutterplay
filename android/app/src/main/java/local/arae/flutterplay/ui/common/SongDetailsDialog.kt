// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import java.util.Locale
import local.arae.flutterplay.R
import local.arae.flutterplay.core.SongDetailsView
import local.arae.flutterplay.data.CoreSession

/** Material 3 dialog showing full metadata, file path/format, bit rate, and ReplayGain tags for a song. */
@Composable
fun SongDetailsDialog(
    core: CoreSession,
    songId: String,
    onDismiss: () -> Unit,
) {
    var loaded by remember(songId) { mutableStateOf<SongDetailsView?>(null) }
    var failed by remember(songId) { mutableStateOf(false) }
    var done by remember(songId) { mutableStateOf(false) }

    LaunchedEffect(songId) {
        runCatching { core.library.songDetails(songId) }
            .onSuccess {
                loaded = it
                failed = it == null
            }
            .onFailure { failed = true }
        done = true
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.song_details)) },
        text = {
            when {
                !done -> ListLoading()
                failed || loaded == null -> Text(
                    text = stringResource(R.string.song_details_unavailable),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                else -> {
                    val d = loaded!!
                    Column(
                        modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        DetailItem(stringResource(R.string.song_details_title), d.song.title)
                        DetailItem(stringResource(R.string.song_details_artist), d.song.artistName)
                        DetailItem(stringResource(R.string.song_details_album), d.song.albumName)
                        if (d.song.trackNumber > 0) {
                            DetailItem(stringResource(R.string.song_details_track), d.song.trackNumber.toString())
                        }
                        if (d.song.discNumber > 0) {
                            DetailItem(stringResource(R.string.song_details_disc), d.song.discNumber.toString())
                        }
                        if (d.year > 0) {
                            DetailItem(stringResource(R.string.song_details_year), d.year.toString())
                        }
                        if (d.genre.isNotEmpty()) {
                            DetailItem(stringResource(R.string.song_details_genre), d.genre)
                        }
                        DetailItem(stringResource(R.string.song_details_duration), formatDuration(d.song.durationMs))
                        if (d.suffix.isNotEmpty()) {
                            DetailItem(stringResource(R.string.song_details_format), d.suffix.uppercase(Locale.ROOT))
                        }
                        if (d.bitRate > 0) {
                            DetailItem(stringResource(R.string.song_details_bit_rate), stringResource(R.string.player_format_kbps, d.bitRate))
                        }
                        if (d.sizeBytes > 0) {
                            DetailItem(stringResource(R.string.song_details_size), formatBytes(d.sizeBytes))
                        }
                        if (d.path.isNotEmpty()) {
                            DetailItem(stringResource(R.string.song_details_path), d.path)
                        }
                        if (d.song.playCount > 0) {
                            DetailItem(stringResource(R.string.song_details_plays), d.song.playCount.toString())
                        }
                        if (d.song.rating > 0) {
                            DetailItem(stringResource(R.string.song_details_rating), "${d.song.rating} / 5")
                        }
                        d.rgTrackGain?.let {
                            DetailItem(stringResource(R.string.song_details_rg_track), String.format(Locale.ROOT, "%+.2f dB", it))
                        }
                        d.rgAlbumGain?.let {
                            DetailItem(stringResource(R.string.song_details_rg_album), String.format(Locale.ROOT, "%+.2f dB", it))
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_close))
            }
        },
    )
}

@Composable
private fun DetailItem(label: String, value: String) {
    if (value.isEmpty()) return
    Row(modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(0.4f),
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(0.6f),
        )
    }
}

private fun formatBytes(bytes: Long): String = when {
    bytes >= 1_048_576L -> String.format(Locale.ROOT, "%.1f MiB", bytes / 1_048_576.0)
    bytes >= 1_024L -> String.format(Locale.ROOT, "%.1f KiB", bytes / 1_024.0)
    else -> "$bytes B"
}
