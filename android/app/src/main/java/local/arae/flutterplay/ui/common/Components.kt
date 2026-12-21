// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.ui.graphics.Color
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.semantics
import androidx.annotation.StringRes
import androidx.annotation.DrawableRes
import androidx.annotation.PluralsRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.GroupModeView
import local.arae.flutterplay.core.GroupRoleView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.DeviceDownloader
import local.arae.flutterplay.data.StreamQuality
import local.arae.flutterplay.data.pinDimmed
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.LocalPlaybackFacts

/** A screen reader says [label] ("Now playing") for the row of the song that plays. [label] is null for the other rows. */
fun Modifier.nowPlayingState(label: String?): Modifier =
    if (label != null) semantics { stateDescription = label } else this

/** The test tag of the scrolling list of a screen. */
const val ListTag = "list"

/** The margin at the left and at the right of lists and tiles (ANDROID_DESIGN.md, section 4). */
val ScreenMargin = 24.dp

/**
 * The space that a scrolling screen leaves below its last row, so that the bottom bar and the pill do not cover the row.
 * The shell sets the value. The default is for a screen that has no bar.
 */
val LocalBottomInset = compositionLocalOf { 0.dp }

/** The core of the app. The root of the app sets it. */
val LocalCore = staticCompositionLocalOf<CoreSession> { error("The root of the app sets the core.") }

/** The settings of the app. The root of the app sets them, and a change shows in every screen at once. */
val LocalSettings = compositionLocalOf { AppSettings() }

/** The maximum bit rate and the format that apply now. The root of the app sets them. */
val LocalStreamQuality = compositionLocalOf { StreamQuality() }

/** True when the system has reduced motion / animator duration scale set to 0. */
val LocalReducedMotion = compositionLocalOf { false }

/** True while the core reads the library from the server. A list that is empty then is not empty for good. */
@Composable
fun rememberSyncing(): Boolean {
    val session by LocalCore.current.session.collectAsStateWithLifecycle()
    return session?.syncing == true
}

/** The top row of a screen: the back arrow at the left and the actions at the right. */
@Composable
fun TopRow(
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    Row(
        modifier = modifier.fillMaxWidth().statusBarsPadding().height(TopRowHeight).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onBack != null) {
            IconButton(onClick = onBack, shapes = IconButtonDefaults.shapes()) {
                Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
            }
        }
        Spacer(Modifier.weight(1f))
        actions()
    }
}

private val TopRowHeight = 64.dp

/** The title of a screen, and an optional line under it. */
@Composable
fun ScreenTitle(title: String, modifier: Modifier = Modifier, subtitle: String? = null) {
    Column(modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin)) {
        Text(
            text = title,
            style = MaterialTheme.typography.headlineMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        if (subtitle != null) {
            Spacer(Modifier.height(8.dp))
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** The letter of a section in a sorted list. */
@Composable
fun SectionLetter(letter: String, modifier: Modifier = Modifier) {
    Text(
        text = letter,
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin, vertical = 12.dp),
    )
}

/** A tile of the shortcut grid (ANDROID_DESIGN.md, sections 7.2 and 7.3): an icon and a label. */
@Composable
fun ShortcutTile(
    @DrawableRes icon: Int,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    PressSurface(
        onClick = onClick,
        modifier = modifier.height(TileHeight),
        shapes = PressShapes(20.dp, 14.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        scale = TilePressedScale,
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Icon(
                painterResource(icon),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(32.dp),
            )
            Spacer(Modifier.height(8.dp))
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
}

private val TileHeight = 108.dp
private const val TilePressedScale = 0.97f

/** The title of a section with the text button "See all". */
@Composable
fun SectionHeader(title: String, onSeeAll: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth().padding(start = ScreenMargin, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = onSeeAll, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.see_all)) }
    }
}

/** An album in a row or in a grid: the cover with the name and the artist under it. */
@Composable
fun AlbumCard(
    album: AlbumRow,
    width: Dp,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    onLongClick: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    PressSurface(
        onClick = onClick,
        onLongClick = onLongClick,
        modifier = modifier.width(width),
        shapes = PressShapes(20.dp, 14.dp),
        color = if (selected) colors.secondaryContainer else Color.Unspecified,
        scale = TilePressedScale,
    ) {
        Column(modifier = if (selected) Modifier.padding(4.dp) else Modifier) {
            Box {
                CoverImage(
                    coverArtId = album.coverArtId,
                    width = width,
                    modifier = Modifier.size(if (selected) width - 8.dp else width),
                    shape = RoundedCornerShape(if (selected) 16.dp else 20.dp),
                )
                rememberPinMark(PinKindView.ALBUM, album.id)?.let {
                    OfflineBadge(it, modifier = Modifier.align(Alignment.BottomEnd).padding(OfflineBadgeInset))
                }
                if (selected) {
                    SelectionCheckBadge(modifier = Modifier.align(Alignment.TopEnd).padding(8.dp))
                }
            }
            Spacer(Modifier.height(8.dp))
            Text(
                text = album.name,
                style = MaterialTheme.typography.bodyLarge,
                color = if (selected) colors.onSecondaryContainer else colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = album.artistName,
                style = MaterialTheme.typography.bodyMedium,
                color = if (selected) colors.onSecondaryContainer else colors.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * A row of a list: a leading element, two lines of text, and an optional element at the end.
 * [container] is the colour of the row, for example for the song that plays now.
 */
@Composable
fun ListRow(
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    container: Color = Color.Unspecified,
    onContainer: Color = MaterialTheme.colorScheme.onSurface,
    onContainerVariant: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    startPadding: Dp = ScreenMargin,
    leading: @Composable () -> Unit,
    trailing: (@Composable RowScope.() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val effectiveContainer = if (selected) colors.secondaryContainer else container
    val effectiveOnContainer = if (selected) colors.onSecondaryContainer else onContainer
    val effectiveOnContainerVariant = if (selected) colors.onSecondaryContainer else onContainerVariant
    PressSurface(
        onClick = onClick,
        onLongClick = onLongClick,
        modifier = modifier.fillMaxWidth(),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        color = effectiveContainer,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = startPadding, end = if (trailing == null) ScreenMargin else 8.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box {
                leading()
                if (selected) {
                    SelectionCheckBadge(modifier = Modifier.align(Alignment.BottomEnd))
                }
            }
            Spacer(Modifier.width(16.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.bodyLarge,
                    color = effectiveOnContainer,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = effectiveOnContainerVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (trailing != null) {
                CompositionLocalProvider(LocalContentColor provides effectiveOnContainerVariant) {
                    trailing()
                }
            }
        }
    }
}

/** The shape of a row of a list: a pill at rest. A press morphs it to a smaller radius. */
val RowRadius = 28.dp
val RowPressedRadius = 16.dp

/** The size of the cover in a row of a list. */
val RowCoverSize = 56.dp

/** A cover in a row of a list. */
@Composable
fun RowCover(coverArtId: String, modifier: Modifier = Modifier, shape: Shape = CoverShape) {
    CoverImage(coverArtId = coverArtId, width = RowCoverSize, modifier = modifier.size(RowCoverSize), shape = shape)
}

/**
 * A song in a list: the cover, the title, a second line, the duration, and the menu of the song.
 * [handle] is the drag handle of a list that the user can reorder. It comes before the cover. [menuEntries] come at the end of the song menu.
 */
@Composable
fun SongListRow(
    song: SongRow,
    subtitle: String,
    onClick: () -> Unit,
    onGoToArtist: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    handle: (@Composable () -> Unit)? = null,
    menuEntries: List<MenuEntry> = emptyList(),
) {
    val current = LocalPlaybackFacts.current.currentSongId == song.id
    val colors = MaterialTheme.colorScheme
    val nowPlaying = stringResource(R.string.queue_now_playing)
    ListRow(
        title = song.title,
        subtitle = subtitle,
        onClick = onClick,
        selected = selected,
        onLongClick = onLongClick,
        modifier = modifier.nowPlayingState(nowPlaying.takeIf { current }),
        container = if (current) colors.primaryContainer else Color.Unspecified,
        onContainer = if (current) colors.onPrimaryContainer else colors.onSurface,
        onContainerVariant = if (current) colors.onPrimaryContainer else colors.onSurfaceVariant,
        startPadding = if (handle != null) HandleRowStart else ScreenMargin,
        leading = {
            if (handle != null) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    handle()
                    RowCover(song.coverArtId)
                }
            } else {
                RowCover(song.coverArtId)
            }
        },
        trailing = {
            val contentVariant = LocalContentColor.current
            rememberSongMark(song.id)?.let { OfflineStateIcon(it, modifier = Modifier.padding(start = 8.dp)) }
            if (song.rating > 0) {
                Text(
                    text = "★ ${song.rating}",
                    style = MaterialTheme.typography.labelSmall,
                    color = if (selected || current) contentVariant else MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(start = 8.dp),
                )
            }
            if (song.playCount > 0) {
                Text(
                    text = "${song.playCount}×",
                    style = MaterialTheme.typography.labelSmall,
                    color = contentVariant,
                    modifier = Modifier.padding(start = 6.dp),
                )
            }
            Text(
                text = formatDuration(song.durationMs),
                style = MaterialTheme.typography.bodyMedium,
                color = contentVariant,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            SongMenu(song = song, onGoToArtist = onGoToArtist, extraEntries = menuEntries)
        },
    )
}

/** The start padding of a row that has a drag handle. The handle has its own space, so the row needs less margin. */
private val HandleRowStart = 8.dp

/** The menu of a song (ANDROID_DESIGN.md, section 7.6). [extraEntries] come after the entries of every song menu. */
@Composable
fun SongMenu(song: SongRow, onGoToArtist: () -> Unit, modifier: Modifier = Modifier, extraEntries: List<MenuEntry> = emptyList()) {
    var expanded by remember { mutableStateOf(false) }
    var detailsOpen by remember { mutableStateOf(false) }
    val core = LocalCore.current
    val context = LocalContext.current
    Box(modifier = modifier) {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes()) {
            Icon(
                painterResource(R.drawable.ic_more_vert),
                contentDescription = stringResource(R.string.action_more_options),
                tint = LocalContentColor.current,
            )
        }
        if (expanded) {
            val actions = LocalPlaybackActions.current
            val pinned = rememberSongPinned(song.id)
            val offline by core.offline.collectAsState()
            val groupState by core.group.collectAsStateWithLifecycle()
            val suggestOnly = groupState?.inGroup == true &&
                groupState?.mode == GroupModeView.HOST_CONTROL &&
                groupState?.role == GroupRoleView.MEMBER
            val queueEntries = if (suggestOnly) {
                listOf(
                    MenuEntry(stringResource(R.string.group_suggest_song), onClick = { actions.addToQueue(listOf(song.id)) }),
                )
            } else {
                listOf(
                    MenuEntry(stringResource(R.string.song_play_next), onClick = { actions.playNext(listOf(song.id)) }),
                    MenuEntry(stringResource(R.string.song_add_to_queue), onClick = { actions.addToQueue(listOf(song.id)) }),
                )
            }
            AppMenu(
                expanded = true,
                onDismiss = { expanded = false },
                entries = queueEntries + listOf(
                    MenuEntry(stringResource(R.string.song_add_to_playlist), onClick = { actions.pickPlaylist(listOf(song.id)) }),
                    MenuEntry(
                        stringResource(if (song.starred) R.string.song_unfavourite else R.string.song_favourite),
                        onClick = { actions.setFavourite(MarkKind.SONG, song.id, !song.starred) },
                    ),
                    MenuEntry(stringResource(R.string.mode_play_similar), onClick = { actions.playSimilar(song.id) }),
                    MenuEntry(stringResource(R.string.song_go_to_artist), onClick = onGoToArtist, enabled = song.artistId.isNotEmpty()),
                    MenuEntry(
                        stringResource(R.string.pin_action),
                        onClick = { if (pinned) core.library.unpin(PinKindView.SONG, song.id) else core.library.pin(PinKindView.SONG, song.id) },
                        selected = pinned,
                        dimmed = pinDimmed(offline.kind, pinned),
                        icon = { Icon(painterResource(R.drawable.ic_check), contentDescription = null) },
                    ),
                    MenuEntry(
                        stringResource(R.string.action_save_to_downloads),
                        onClick = { DeviceDownloader.saveToDownloads(context, core, PinKindView.SONG, song.id) },
                        enabled = offline.kind == OfflineKindView.ONLINE,
                    ),
                    MenuEntry(stringResource(R.string.song_details), onClick = { detailsOpen = true }),
                ) + extraEntries,
            )
        }
    }
    if (detailsOpen) {
        SongDetailsDialog(core = core, songId = song.id, onDismiss = { detailsOpen = false })
    }
}

/** The loading indicator of a list that has no row yet. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ListLoading(modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) {
        LoadingIndicator()
    }
}

/** The text of a list that has no row. */
@Composable
fun ListMessage(text: String, modifier: Modifier = Modifier, actionLabel: String? = null, onAction: () -> Unit = {}) {
    Column(
        modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin, vertical = 48.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (actionLabel != null) {
            TextButton(onClick = onAction, shapes = ButtonDefaults.shapes()) { Text(actionLabel) }
        }
    }
}

/** The state text of a paged list that has no row: loading, an error, or an empty list. */
@Composable
fun <T> PagedListStatus(list: PagedList<T>, syncing: Boolean, emptyText: String, modifier: Modifier = Modifier) {
    when {
        list.count > 0 -> Unit
        list.failed -> ListMessage(
            text = stringResource(R.string.error_list),
            modifier = modifier,
            actionLabel = stringResource(R.string.action_retry),
            onAction = list::retry,
        )
        list.loading || list.total == null || syncing -> ListLoading(modifier)
        else -> ListMessage(text = emptyText, modifier = modifier)
    }
}

/** The text "86 artists". */
@Composable
fun countText(@PluralsRes plural: Int, count: Int): String = pluralStringResource(plural, count, count)

/** The length of a song as `m:ss`, or `h:mm:ss` from one hour. */
fun formatDuration(milliseconds: Long): String {
    val seconds = (milliseconds / 1000).coerceAtLeast(0)
    val hours = seconds / 3600
    val minutes = seconds % 3600 / 60
    val rest = seconds % 60
    return if (hours > 0) "%d:%02d:%02d".format(hours, minutes, rest) else "%d:%02d".format(minutes, rest)
}

/** The padding of a scrolling list: the space for the bar and the pill at the end. */
@Composable
fun bottomListPadding(): PaddingValues = PaddingValues(bottom = LocalBottomInset.current)

/** The text of an empty list. Offline mode has its own text: the list shows only what is on the device. */
@Composable
fun emptyText(@StringRes online: Int, @StringRes offline: Int): String {
    val offlineMode by LocalCore.current.playableOnly.collectAsStateWithLifecycle()
    return stringResource(if (offlineMode) offline else online)
}
