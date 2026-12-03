// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.ui.common.itemMotion
import androidx.compose.foundation.shape.CircleShape
import local.arae.flutterplay.ui.common.PressShapes
import kotlin.math.abs
import kotlin.math.roundToInt
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.nowPlayingState
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.snap
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.ui.unit.IntSize
import local.arae.flutterplay.ui.common.LocalReducedMotion
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import local.arae.flutterplay.data.SeekHold
import local.arae.flutterplay.data.StreamQuality
import local.arae.flutterplay.data.TranscodeFormat
import local.arae.flutterplay.data.toCore
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import local.arae.flutterplay.ui.common.AnimatedHeart
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.PlayPauseIcon
import local.arae.flutterplay.ui.common.SwappedIcon
import local.arae.flutterplay.ui.group.GroupReconnectBanner
import androidx.compose.ui.draw.alpha
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.util.Locale
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.SleepModeView
import local.arae.flutterplay.core.SleepView
import local.arae.flutterplay.core.StreamView
import local.arae.flutterplay.core.streamIsTranscoded
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.CoverVisualiserPlacement
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.playback.rememberOutputDevice
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.LocalStreamQuality
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.PressArea
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.SheetShape
import local.arae.flutterplay.ui.common.formatDuration
import local.arae.flutterplay.ui.common.pressClickable
import local.arae.flutterplay.ui.common.pressScale
import local.arae.flutterplay.ui.common.pressToggleable
import local.arae.flutterplay.ui.common.pressedKeyColor
import local.arae.flutterplay.ui.common.rememberPressSource

/** The test tags of the player. */
object PlayerTags {
    const val Screen = "player"
    const val Play = "player-play"
    const val Queue = "player-queue-list"
    const val Seek = "player-seek"
    const val Lyrics = "player-lyrics"
    const val Visualiser = "player-visualiser"
}

private val SideMargin = 20.dp
private val CoverMaxWidth = 372.dp
private val PanelShape = RoundedCornerShape(topStart = 44.dp, topEnd = 44.dp)
private val SwipeDistance = 80.dp
private val QuietKey = 50.dp
private val RoundKey = 66.dp
private val PlayKeyWidth = 131.dp
private val PlayKeyHeight = 81.dp
private const val MULTIPLIER_EPSILON = 0.005f
private const val MULTIPLIER_STEP = 0.05f
private val SpeedRange = 0.25f..2.50f
private val PitchRange = 0.50f..2.00f
private val SpeedPresets = listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 2.0f)
private val PitchPresets = listOf(0.75f, 1.0f, 1.25f, 1.5f)
private val PlayKeyPressedRadius = 24.dp
private val QuietKeyPressedRadius = 16.dp
private val CheckedKeyRadius = 18.dp
private const val CheckedKeyAlpha = 0.16f
private val RoundKeyPressedRadius = 20.dp
private val QueueRowRadius = 24.dp
private val QueueRowPressedRadius = 14.dp
private const val LinkPressedScale = 0.96f

/** The height of the touch area of the progress line. The line itself is 30 dp high (ANDROID_DESIGN.md, section 4). */
private val SeekTouchHeight = 48.dp
private val ThumbWidth = 4.dp
private val ThumbDraggedWidth = 2.dp
private val ThumbHeight = 24.dp
/** The gap between the played part and the track. The handle sits in its centre with 6 dp of space on each side (the space of the Material 3 slider). */
private val ThumbGap = 16.dp

/** How far the expanded panel shrinks while the back gesture runs, at full progress. */
private const val PanelBackScaleDrop = 0.08f
private val SleepMinutes = listOf(15, 30, 45, 60, 90)

private fun formatSpeed(speed: Float): String {
    val hundredths = (speed * 100f).roundToInt()
    val whole = hundredths / 100
    val frac = hundredths % 100
    return if (frac % 10 == 0) "$whole.${frac / 10}" else "$whole.%02d".format(frac)
}

private fun formatMultiplier(value: Float): String = "%.2fx".format(Locale.US, value)

private fun snapHundredths(value: Float, range: ClosedFloatingPointRange<Float>): Float =
    ((value * 100f).roundToInt() / 100f).coerceIn(range.start, range.endInclusive)

/**
 * The full-screen player (ANDROID_DESIGN.md, section 7.8). It is a layer over the app, not a destination.
 * The panel has two states: normal, and expanded with the queue list ([expanded]). [PlayerLayer] owns the state and the back gesture.
 */
@Composable
fun PlayerScreen(
    core: CoreSession,
    expanded: Boolean,
    onExpandedChange: (Boolean) -> Unit,
    /** The progress of the back gesture while the queue is expanded (0 to 1). The panel follows it. The layer follows the gesture otherwise. */
    panelBackProgress: () -> Float,
    onClose: () -> Unit,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onPickPlaylist: (List<String>) -> Unit,
    onEqualizer: () -> Unit = {},
    onGroup: () -> Unit = {},
) {
    val player by rememberStablePlayer(core)
    val queue by core.queue.collectAsStateWithLifecycle()
    val upNextIds by core.upNext.collectAsStateWithLifecycle()
    val stream by core.stream.collectAsStateWithLifecycle()
    val sleep by core.sleepTimer.collectAsStateWithLifecycle()
    val groupState by core.group.collectAsStateWithLifecycle()
    val inGroup = groupState?.inGroup == true
    val canControl = !inGroup || (groupState?.canControl == true)
    val hostControlsText = stringResource(R.string.group_refused_not_allowed)
    val entryId = player?.currentEntryId ?: 0uL
    val row = remember(queue, entryId) { queue.firstOrNull { it.entryId == entryId } }
    var overflowOpen by rememberSaveable { mutableStateOf(false) }
    var bookmarkDialogOpen by rememberSaveable { mutableStateOf(false) }
    // The lyrics or full-screen visualiser take the place of the cover. The choice stays from song to song.
    var lyricsOpen by rememberSaveable { mutableStateOf(false) }
    var visualiserOpen by rememberSaveable { mutableStateOf(false) }
    val visualiserSettings = LocalSettings.current.visualiser
    val canToggleVisualiser = visualiserSettings.enabled && visualiserSettings.coverPlacement == CoverVisualiserPlacement.ToggleFull
    val showFullVisualiser = visualiserOpen && canToggleVisualiser
    val position = rememberPositionMs(core)
    val motion = MaterialTheme.motionScheme

    // The player closes when the queue has no current song (the user cleared the queue).
    LaunchedEffect(row == null) { if (row == null) onClose() }
    val current = row ?: return
    val state = player ?: return

    Surface(
        modifier = Modifier
            .fillMaxSize()
            .testTag(PlayerTags.Screen),
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        val reducedMotion = LocalReducedMotion.current
        val spatialSpec = if (reducedMotion) snap<IntSize>() else motion.defaultSpatialSpec<IntSize>()
        val effectsSpec = if (reducedMotion) snap<Float>() else motion.defaultEffectsSpec<Float>()
        val fastEffectsSpec = if (reducedMotion) snap<Float>() else motion.fastEffectsSpec<Float>()
        val panelTopPadding by animateDpAsState(
            targetValue = if (expanded) 8.dp else 26.dp,
            animationSpec = if (reducedMotion) snap() else motion.defaultSpatialSpec(),
            label = "panelTopPadding",
        )

        Column(modifier = Modifier.fillMaxSize()) {
            TopBar(
                current,
                lyricsOpen = lyricsOpen,
                showVisualiserToggle = canToggleVisualiser,
                visualiserOpen = showFullVisualiser,
                onClose = onClose,
                onLyrics = {
                    lyricsOpen = !lyricsOpen
                    if (lyricsOpen) visualiserOpen = false
                    if (expanded) onExpandedChange(false)
                },
                onVisualiser = {
                    visualiserOpen = !visualiserOpen
                    if (visualiserOpen) lyricsOpen = false
                    if (expanded) onExpandedChange(false)
                },
                onMore = { overflowOpen = true },
            )
            GroupReconnectBanner(visible = inGroup && groupState?.reconnecting == true)
            AnimatedVisibility(
                visible = expanded,
                enter = expandVertically(spatialSpec, expandFrom = Alignment.Top) + fadeIn(effectsSpec),
                exit = shrinkVertically(spatialSpec, shrinkTowards = Alignment.Top) + fadeOut(fastEffectsSpec),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = SideMargin).padding(top = 8.dp, bottom = 16.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    CoverImage(current.song.coverArtId, 104.dp, Modifier.size(104.dp), RoundedCornerShape(16.dp))
                    Spacer(Modifier.width(16.dp))
                    Heading(
                        row = current,
                        modifier = Modifier.weight(1f),
                        onFavourite = { core.library.setFavourite(MarkKind.SONG, current.song.id, !current.song.starred) },
                        onAlbum = { if (current.song.albumId.isNotEmpty()) { onAlbum(current.song.albumId); onClose() } },
                        onArtist = { if (current.song.artistId.isNotEmpty()) { onArtist(current.song.artistId); onClose() } },
                    )
                }
            }
            AnimatedVisibility(
                visible = !expanded,
                modifier = if (!expanded) Modifier.weight(1f) else Modifier,
                enter = expandVertically(spatialSpec) + fadeIn(effectsSpec),
                exit = shrinkVertically(spatialSpec) + fadeOut(fastEffectsSpec),
            ) {
                when {
                    lyricsOpen -> LyricsPanel(core = core, song = current.song, position = position, modifier = Modifier.fillMaxSize())
                    showFullVisualiser -> VisualiserView(
                        settings = visualiserSettings,
                        surfaceColor = MaterialTheme.colorScheme.surface,
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = SideMargin, vertical = 16.dp)
                            .testTag(VisualiserTags.FullView),
                    )
                    else -> CoverZone(
                        row = current,
                        visualiserSettings = visualiserSettings,
                        modifier = Modifier.fillMaxSize(),
                        onSwipeDown = onClose,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .then(if (expanded) Modifier.weight(1f) else Modifier)
                    .fillMaxWidth()
                    .graphicsLayer {
                        val scale = 1f - PanelBackScaleDrop * panelBackProgress()
                        scaleX = scale
                        scaleY = scale
                        transformOrigin = TransformOrigin(0.5f, 1f)
                    }
                    .clip(PanelShape)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
            ) {
                if (visualiserSettings.enabled && visualiserSettings.showInSheetBackdrop) {
                    VisualiserView(
                        settings = visualiserSettings,
                        backdropMode = true,
                        surfaceColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                        modifier = Modifier.matchParentSize(),
                    )
                }
                Column(
                    modifier = Modifier
                        .then(if (expanded) Modifier.fillMaxSize() else Modifier.fillMaxWidth())
                        .padding(start = SideMargin, end = SideMargin, top = panelTopPadding, bottom = 14.dp)
                        .navigationBarsPadding(),
                ) {
                Column(
                    modifier = Modifier.verticalSwipe(
                        onUp = { onExpandedChange(true) },
                        onDown = { if (expanded) onExpandedChange(false) },
                    ),
                ) {
                    AnimatedVisibility(
                        visible = expanded,
                        enter = expandVertically(spatialSpec, expandFrom = Alignment.Top) + fadeIn(effectsSpec),
                        exit = shrinkVertically(spatialSpec, shrinkTowards = Alignment.Top) + fadeOut(fastEffectsSpec),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(bottom = 12.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(width = 40.dp, height = 4.dp)
                                    .clip(CircleShape)
                                    .background(MaterialTheme.colorScheme.outline),
                            )
                        }
                    }
                    AnimatedVisibility(
                        visible = !expanded,
                        enter = expandVertically(spatialSpec, expandFrom = Alignment.Top) + fadeIn(effectsSpec),
                        exit = shrinkVertically(spatialSpec, shrinkTowards = Alignment.Top) + fadeOut(fastEffectsSpec),
                    ) {
                        Column(modifier = Modifier.fillMaxWidth()) {
                            Heading(
                                row = current,
                                modifier = Modifier.fillMaxWidth(),
                                onFavourite = { core.library.setFavourite(MarkKind.SONG, current.song.id, !current.song.starred) },
                                onAlbum = { if (current.song.albumId.isNotEmpty()) { onAlbum(current.song.albumId); onClose() } },
                                onArtist = { if (current.song.artistId.isNotEmpty()) { onArtist(current.song.artistId); onClose() } },
                            )
                            if (visualiserSettings.enabled && visualiserSettings.showInStrip) {
                                Spacer(Modifier.height(8.dp))
                                VisualiserStrip(
                                    settings = visualiserSettings,
                                    surfaceColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                                )
                            }
                        }
                    }
                    // The touch area of the line is 48 dp high, 9 dp more than the line at each side. The gaps are smaller by the same size.
                    Spacer(Modifier.height(5.dp))
                    SeekBar(
                        position = position,
                        durationMs = state.durationMs,
                        playing = state.playing,
                        hold = core.seekHold,
                        enabled = canControl,
                        onSeek = { if (canControl) core.seek(it) else core.postMessage(hostControlsText) },
                    )
                    Spacer(Modifier.height(9.dp))
                    Cluster(
                        playing = state.playing,
                        shuffle = state.shuffle,
                        repeat = state.repeat,
                        repeatCount = state.repeatCount,
                        enabled = canControl,
                        onShuffle = { if (canControl) core.library.setShuffle(!state.shuffle) else core.postMessage(hostControlsText) },
                        onPrevious = { if (canControl) core.library.previous() else core.postMessage(hostControlsText) },
                        onPlayPause = { if (canControl) core.library.togglePlayPause() else core.postMessage(hostControlsText) },
                        onNext = { if (canControl) core.library.next() else core.postMessage(hostControlsText) },
                        onRepeat = { if (canControl) core.library.setRepeat(state.repeat.next()) else core.postMessage(hostControlsText) },
                    )
                    Spacer(Modifier.height(18.dp))
                    Chips(
                        core = core,
                        row = current,
                        stream = stream,
                        queueSize = queue.size,
                        index = state.queueIndex?.toInt() ?: 0,
                        player = state,
                        sleep = sleep,
                        inGroup = inGroup,
                        groupName = groupState?.groupName.orEmpty(),
                        onQueue = { onExpandedChange(!expanded) },
                        onGroup = { onGroup(); onClose() },
                    )
                }
                AnimatedVisibility(
                    visible = expanded,
                    modifier = Modifier.weight(1f, fill = false),
                    enter = expandVertically(spatialSpec, expandFrom = Alignment.Top) + fadeIn(effectsSpec),
                    exit = shrinkVertically(spatialSpec, shrinkTowards = Alignment.Top) + fadeOut(fastEffectsSpec),
                ) {
                    Column(modifier = Modifier.fillMaxSize()) {
                        Spacer(Modifier.height(12.dp))
                        // The panel shows the play order. A tap plays the song at its row in the list of the core.
                        val shown = panelRows(queue, upNextIds, entryId, state.shuffle)
                        QueueList(
                            queue = shown,
                            currentEntryId = entryId,
                            onPlay = { index ->
                                if (!canControl) {
                                    core.postMessage(hostControlsText)
                                } else {
                                    val at = queue.indexOfFirst { it.entryId == shown.getOrNull(index)?.entryId }
                                    if (at >= 0) core.library.playIndex(at.toUInt())
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                }
            }
        }
    }
    if (overflowOpen) {
        OverflowSheet(
            core = core,
            row = current,
            player = state,
            onDismiss = { overflowOpen = false },
            onPickPlaylist = { overflowOpen = false; onPickPlaylist(listOf(current.song.id)) },
            onAlbum = { if (current.song.albumId.isNotEmpty()) { overflowOpen = false; onAlbum(current.song.albumId); onClose() } },
            onArtist = { if (current.song.artistId.isNotEmpty()) { overflowOpen = false; onArtist(current.song.artistId); onClose() } },
            onEqualizer = { overflowOpen = false; onEqualizer(); onClose() },
            onBookmark = { overflowOpen = false; bookmarkDialogOpen = true },
            onGroup = { overflowOpen = false; onGroup(); onClose() },
        )
    }
    if (bookmarkDialogOpen) {
        BookmarkDialog(
            onDismiss = { bookmarkDialogOpen = false },
            onSave = { comment ->
                core.library.bookmarkCurrent(comment)
                bookmarkDialogOpen = false
            },
        )
    }
}

internal fun RepeatView.next(): RepeatView = when (this) {
    RepeatView.OFF -> RepeatView.ALL
    RepeatView.ALL -> RepeatView.ONE
    RepeatView.ONE -> RepeatView.OFF
}

/** A drag up or down of at least [SwipeDistance] calls [onUp] or [onDown]. */
private fun Modifier.verticalSwipe(onUp: () -> Unit, onDown: () -> Unit): Modifier = composed {
    val up by rememberUpdatedState(onUp)
    val down by rememberUpdatedState(onDown)
    pointerInput(Unit) {
        val distance = SwipeDistance.toPx()
        var total = 0f
        detectVerticalDragGestures(
            onDragStart = { total = 0f },
            onDragEnd = {
                if (total < -distance) up() else if (total > distance) down()
            },
            onVerticalDrag = { _, amount -> total += amount },
        )
    }
}

@Composable
private fun TopBar(
    row: QueueRow,
    lyricsOpen: Boolean,
    showVisualiserToggle: Boolean,
    visualiserOpen: Boolean,
    onClose: () -> Unit,
    onLyrics: () -> Unit,
    onVisualiser: () -> Unit,
    onMore: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth().statusBarsPadding().height(48.dp).padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onClose, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_keyboard_arrow_down), contentDescription = stringResource(R.string.player_collapse))
        }
        val album = row.song.albumName
        val year = row.year.takeIf { it > 0 }
        Row(modifier = Modifier.weight(1f), horizontalArrangement = Arrangement.Center) {
            Text(
                text = album,
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            if (year != null) {
                Text(
                    text = " · $year",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
        }
        if (showVisualiserToggle) {
            IconToggleButton(
                checked = visualiserOpen,
                onCheckedChange = { onVisualiser() },
                shapes = IconButtonDefaults.toggleableShapes(),
                colors = IconButtonDefaults.iconToggleButtonColors(
                    checkedContainerColor = MaterialTheme.colorScheme.primaryContainer,
                    checkedContentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                ),
                modifier = Modifier.testTag(PlayerTags.Visualiser),
            ) {
                Icon(
                    painterResource(R.drawable.ic_equalizer),
                    contentDescription = stringResource(if (visualiserOpen) R.string.player_show_cover else R.string.player_show_visualiser),
                )
            }
        }
        IconToggleButton(
            checked = lyricsOpen,
            onCheckedChange = { onLyrics() },
            shapes = IconButtonDefaults.toggleableShapes(),
            colors = IconButtonDefaults.iconToggleButtonColors(
                checkedContainerColor = MaterialTheme.colorScheme.primaryContainer,
                checkedContentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            ),
            modifier = Modifier.testTag(PlayerTags.Lyrics),
        ) {
            Icon(
                painterResource(R.drawable.ic_lyrics),
                contentDescription = stringResource(if (lyricsOpen) R.string.player_show_cover else R.string.player_show_lyrics),
            )
        }
        IconButton(onClick = onMore, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
        }
    }
}

@Composable
private fun CoverZone(
    row: QueueRow,
    visualiserSettings: VisualiserSettings,
    onSwipeDown: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val swipe by rememberUpdatedState(onSwipeDown)
    BoxWithConstraints(
        modifier = modifier.fillMaxWidth().pointerInput(Unit) {
            val distance = SwipeDistance.toPx()
            var total = 0f
            detectVerticalDragGestures(
                onDragStart = { total = 0f },
                onDragEnd = { if (total > distance) swipe() },
                onVerticalDrag = { _, amount -> total += amount },
            )
        },
        contentAlignment = Alignment.Center,
    ) {
        val side = minOf(CoverMaxWidth, maxWidth - SideMargin * 2, maxHeight - 16.dp).coerceAtLeast(0.dp)
        if (visualiserSettings.enabled && visualiserSettings.coverPlacement == CoverVisualiserPlacement.BehindArt) {
            VisualiserView(
                settings = visualiserSettings,
                backdropMode = true,
                surfaceColor = MaterialTheme.colorScheme.surface,
                modifier = Modifier.fillMaxSize(),
            )
        }
        if (visualiserSettings.enabled && visualiserSettings.coverPlacement == CoverVisualiserPlacement.AroundArt) {
            VisualiserView(
                settings = visualiserSettings,
                overrideStyle = VisualiserStyle.Circular,
                circularInsetFraction = 0.62f,
                surfaceColor = MaterialTheme.colorScheme.surface,
                modifier = Modifier.size(side),
            )
            val artSide = side * 0.58f
            CoverImage(row.song.coverArtId, artSide, Modifier.size(artSide), CircleShape)
        } else {
            CoverImage(row.song.coverArtId, side, Modifier.size(side), RoundedCornerShape(20.dp))
        }
    }
}

/** The title with the heart, and the line with the links to the artist and to the album. */
@Composable
private fun Heading(
    row: QueueRow,
    onFavourite: () -> Unit,
    onAlbum: () -> Unit,
    onArtist: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier) {
        Row(verticalAlignment = Alignment.Top) {
            Text(
                text = row.song.title,
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Heart(row.song.starred, onFavourite)
        }
        if (row.song.artistName.isNotEmpty() || row.song.albumName.isNotEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (row.song.artistName.isNotEmpty()) {
                    val hasArtist = row.song.artistId.isNotEmpty()
                    Text(
                        text = row.song.artistName,
                        style = MaterialTheme.typography.titleMedium,
                        color = if (hasArtist) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false).then(if (hasArtist) Modifier.linkTarget(onArtist) else Modifier),
                    )
                }
                if (row.song.artistName.isNotEmpty() && row.song.albumName.isNotEmpty()) {
                    Text(
                        text = " · ",
                        style = MaterialTheme.typography.titleMedium,
                        color = if (row.song.artistId.isNotEmpty() || row.song.albumId.isNotEmpty()) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                    )
                }
                if (row.song.albumName.isNotEmpty()) {
                    val hasAlbum = row.song.albumId.isNotEmpty()
                    Text(
                        text = row.song.albumName,
                        style = MaterialTheme.typography.titleMedium,
                        color = if (hasAlbum) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false).then(if (hasAlbum) Modifier.linkTarget(onAlbum) else Modifier),
                    )
                }
            }
        }
    }
}

/** The heart. One label ("Favourite") and the state of a check box, so a screen reader says whether the song is a favourite. */
/** A link in text: the touch area is 48 dp high, and the text sits in its middle. */
@Composable
private fun Modifier.linkTarget(onClick: () -> Unit): Modifier {
    val source = rememberPressSource()
    return this.pressClickable(source, onClick = onClick)
        .heightIn(min = 48.dp)
        .wrapContentHeight(Alignment.CenterVertically)
        .pressScale(source, LinkPressedScale)
}

@Composable
private fun Heart(favourite: Boolean, onClick: () -> Unit) {
    val label = stringResource(R.string.action_favourite)
    IconToggleButton(
        checked = favourite,
        onCheckedChange = { onClick() },
        shapes = IconButtonDefaults.toggleableShapes(),
        modifier = Modifier.semantics { contentDescription = label },
    ) {
        // The toggle names the heart. The animated icon has no description.
        AnimatedHeart(
            favourite = favourite,
            tint = if (favourite) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            size = 32.dp,
        )
    }
}

/**
 * The progress line, with the elapsed time at the left and the remaining time at the right. The line is wavy while the song
 * plays and flat while it is paused. A drag or a tap on the line seeks.
 */
@Composable
private fun SeekBar(
    position: androidx.compose.runtime.State<Long>,
    durationMs: Long,
    playing: Boolean,
    /** The target of the last seek until the player reports it. The line shows the target and not the old position (see [SeekHold]). */
    hold: SeekHold,
    enabled: Boolean = true,
    onSeek: (Long) -> Unit,
) {
    var dragShare by remember { mutableStateOf<Float?>(null) }
    val seek by rememberUpdatedState(onSeek)
    val shownMs = { hold.target ?: position.value }
    val share = { dragShare ?: if (durationMs > 0) (shownMs().toFloat() / durationMs).coerceIn(0f, 1f) else 0f }
    val thumbWidth = animateDpAsState(if (dragShare != null) ThumbDraggedWidth else ThumbWidth, MaterialTheme.motionScheme.fastSpatialSpec(), label = "thumb")
    val thumbColor = MaterialTheme.colorScheme.primary
    val density = androidx.compose.ui.platform.LocalDensity.current
    val strokeWidth = with(density) { 6.dp.toPx() }
    val stroke = remember(strokeWidth) { Stroke(width = strokeWidth, cap = StrokeCap.Round) }
    var lineWidth by remember { mutableFloatStateOf(0f) }
    val geometry = remember(lineWidth, density) {
        with(density) { SeekGeometry(lineWidth, strokeWidth / 2, ThumbGap.toPx(), ThumbWidth.toPx()) }
    }
    val seekLabel = stringResource(R.string.player_seek)
    Column {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(SeekTouchHeight)
                .onSizeChanged { lineWidth = it.width.toFloat() }
                .testTag(PlayerTags.Seek)
                .semantics {
                    // A screen reader reads the position and moves it with the volume keys or the adjust gesture. The value counts whole seconds.
                    contentDescription = seekLabel
                    val seconds = (shownMs() / 1000L).toFloat()
                    val total = (durationMs / 1000L).toFloat().coerceAtLeast(0f)
                    progressBarRangeInfo = ProgressBarRangeInfo(seconds.coerceIn(0f, total), 0f..total)
                    setProgress { target ->
                        if (durationMs <= 0) return@setProgress false
                        seek((target.coerceIn(0f, total) * 1000L).toLong())
                        true
                    }
                }
                .drawWithContent {
                    drawContent()
                    // The handle of the Expressive slider: a rounded bar in the centre of the gap.
                    val width = thumbWidth.value.toPx()
                    val height = ThumbHeight.toPx()
                    drawRoundRect(
                        color = thumbColor,
                        topLeft = Offset(geometry.handleCentre(share()) - width / 2, (size.height - height) / 2),
                        size = Size(width, height),
                        cornerRadius = CornerRadius(width / 2),
                    )
                }
                .pointerInput(durationMs, enabled) {
                    detectTapGestures { offset ->
                        if (!enabled) {
                            seek(0L)
                        } else if (durationMs > 0) {
                            seek((offset.x / size.width).coerceIn(0f, 1f).times(durationMs).toLong())
                        }
                    }
                }
                .pointerInput(durationMs, enabled) {
                    if (!enabled) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { offset -> dragShare = (offset.x / size.width).coerceIn(0f, 1f) },
                        onDragEnd = {
                            dragShare?.let { if (durationMs > 0) seek((it * durationMs).toLong()) }
                            dragShare = null
                        },
                        onDragCancel = { dragShare = null },
                        onHorizontalDrag = { change, _ -> dragShare = (change.position.x / size.width).coerceIn(0f, 1f) },
                    )
                },
            contentAlignment = Alignment.Center,
        ) {
            LinearWavyProgressIndicator(
                progress = { geometry.indicatorProgress(share()) },
                // The indicator makes its own gap smaller near the start of the line, so the gap of the handle is cut out of the drawing.
                modifier = Modifier.fillMaxWidth().drawWithContent {
                    val at = share()
                    clipRect(left = geometry.gapStart(at), right = geometry.gapEnd(at), clipOp = ClipOp.Difference) {
                        this@drawWithContent.drawContent()
                    }
                },
                stroke = stroke,
                trackStroke = stroke,
                gapSize = ThumbGap,
                // The indicator animates the change of the amplitude by itself: the wave flattens when the song pauses.
                amplitude = { if (playing) 1f else 0f },
                wavelength = 30.dp,
            )
        }
        Row(modifier = Modifier.fillMaxWidth()) {
            Elapsed(shownMs, durationMs, remaining = false, modifier = Modifier.weight(1f), dragShare = { dragShare })
            Elapsed(shownMs, durationMs, remaining = true, modifier = Modifier.weight(1f), dragShare = { dragShare })
        }
    }
}

/** The elapsed or the remaining time. Only this text recomposes when the position changes. */
@Composable
private fun Elapsed(
    position: () -> Long,
    durationMs: Long,
    remaining: Boolean,
    dragShare: () -> Float?,
    modifier: Modifier = Modifier,
) {
    val millis = dragShare()?.let { (it * durationMs).toLong() } ?: position()
    val text = when {
        remaining && durationMs <= 0L -> ""
        remaining -> "−" + formatDuration((durationMs - millis).coerceAtLeast(0))
        else -> formatDuration(millis)
    }
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = if (remaining) TextAlign.End else TextAlign.Start,
        modifier = modifier,
    )
}

/** The five keys: shuffle, previous, play or pause, next, repeat. */
@Composable
private fun Cluster(
    playing: Boolean,
    shuffle: Boolean,
    repeat: RepeatView,
    repeatCount: Int,
    enabled: Boolean = true,
    onShuffle: () -> Unit,
    onPrevious: () -> Unit,
    onPlayPause: () -> Unit,
    onNext: () -> Unit,
    onRepeat: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth().alpha(if (enabled) 1f else DIMMED_ALPHA),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        QuietKey(
            icon = R.drawable.ic_shuffle,
            description = stringResource(R.string.player_shuffle),
            checked = shuffle,
            onClick = onShuffle,
            on = shuffle,
        )
        RoundKey(R.drawable.ic_skip_previous, stringResource(R.string.pill_previous), onPrevious)
        val playSource = rememberPressSource()
        val playLabel = stringResource(if (playing) R.string.pill_pause else R.string.pill_play)
        PressArea(
            source = playSource,
            hit = Modifier
                .size(width = PlayKeyWidth, height = PlayKeyHeight)
                .testTag(PlayerTags.Play)
                .pressClickable(playSource, onClick = onPlayPause)
                .semantics { contentDescription = playLabel },
            visual = Modifier.fillMaxSize(),
            shapes = PressShapes(PlayKeyHeight / 2, PlayKeyPressedRadius),
            color = colors.primary,
            pressedColor = colors.primary,
        ) {
            PlayPauseIcon(playing = playing, tint = colors.onPrimary, size = 40.dp)
        }
        RoundKey(R.drawable.ic_skip_next, stringResource(R.string.pill_next), onNext)
        QuietKey(
            icon = if (repeat == RepeatView.ONE) R.drawable.ic_repeat_one else R.drawable.ic_repeat,
            description = stringResource(R.string.player_repeat),
            checked = repeat != RepeatView.OFF,
            onClick = onRepeat,
            state = when (repeat) {
                RepeatView.OFF -> stringResource(R.string.repeat_off)
                RepeatView.ALL -> stringResource(R.string.repeat_all)
                RepeatView.ONE -> stringResource(R.string.repeat_one_times, repeatCountText(repeatCount))
            },
        )
    }
}

/**
 * A quiet key of the cluster (shuffle and repeat). It is a toggle: while it is [checked] the icon is `primary` and a faint `primary`
 * container shows in a rounded square. The change between the two states animates: the shape morphs from the circle to the square,
 * the container and the icon colour change, all with springs of the motion scheme. The state holds after the release.
 */
@Composable
private fun QuietKey(
    @DrawableRes icon: Int,
    description: String,
    checked: Boolean,
    onClick: () -> Unit,
    /** The on or off state of a switch key (shuffle). Null for a key that has no such state. */
    on: Boolean? = null,
    /** The value of a key that has more than two states (repeat). */
    state: String? = null,
) {
    val source = rememberPressSource()
    val colors = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val base = Modifier.size(QuietKey)
    val tint by animateColorAsState(if (checked) colors.primary else colors.onSurfaceVariant, motion.fastEffectsSpec(), label = "keyTint")
    val checkedShare by animateFloatAsState(if (checked) 1f else 0f, motion.fastSpatialSpec(), label = "keyShape")
    val restRadius = QuietKey / 2 + (CheckedKeyRadius - QuietKey / 2) * checkedShare
    PressArea(
        source = source,
        hit = when {
            on != null -> base.pressToggleable(source, value = on, role = Role.Switch, onValueChange = { onClick() })
            else -> base.pressClickable(source, onClick = onClick)
        }.semantics {
            contentDescription = description
            if (state != null) stateDescription = state
        },
        visual = Modifier.fillMaxSize(),
        shapes = PressShapes(restRadius.coerceAtLeast(0.dp), QuietKeyPressedRadius),
        color = if (checked) colors.primary.copy(alpha = CheckedKeyAlpha) else tint.copy(alpha = 0f),
        pressedColor = if (checked) colors.primary.copy(alpha = CheckedKeyAlpha + 0.12f) else pressedKeyColor(tint),
    ) {
        SwappedIcon(icon = icon, tint = tint)
    }
}

@Composable
private fun RoundKey(@DrawableRes icon: Int, description: String, onClick: () -> Unit) {
    val source = rememberPressSource()
    val colors = MaterialTheme.colorScheme
    PressArea(
        source = source,
        hit = Modifier.size(RoundKey).pressClickable(source, onClick = onClick),
        visual = Modifier.fillMaxSize(),
        shapes = PressShapes(RoundKey / 2, RoundKeyPressedRadius),
        color = colors.surfaceContainerHighest,
        pressedColor = colors.surfaceContainerHighest,
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = colors.onSurface)
    }
}

/** The chips: format, queue position, output device, speed, and sleep timer. The row scrolls and fades out at the right end. */
@Composable
private fun Chips(
    core: CoreSession,
    row: QueueRow,
    stream: StreamView,
    queueSize: Int,
    index: Int,
    player: PlayerView,
    sleep: SleepView?,
    inGroup: Boolean,
    groupName: String,
    onQueue: () -> Unit,
    onGroup: () -> Unit,
) {
    val speed = player.speed.toFloat()
    val app = LocalContext.current.applicationContext as FlutterplayApplication
    val pitch by app.playbackPitch.collectAsStateWithLifecycle()
    val settings = LocalSettings.current
    val quality = LocalStreamQuality.current
    val (outputName, showSwitcher) = rememberOutputDevice()
    var speedOpen by remember { mutableStateOf(false) }
    var sleepOpen by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithContent {
                drawContent()
                drawRect(
                    brush = Brush.horizontalGradient(
                        0.88f to Color.Black,
                        1f to Color.Transparent,
                    ),
                    blendMode = BlendMode.DstIn,
                )
            }
            .horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (settings.chips.format) {
            val transcoded = stream.isTranscodedFor(row, quality)
            formatText(row, stream, transcoded, quality.format)?.let { text ->
                val colors = MaterialTheme.colorScheme
                PlayerChip(
                    icon = null,
                    text = text,
                    onClick = null,
                    container = if (transcoded) colors.tertiaryContainer else colors.surfaceContainerHighest,
                    content = if (transcoded) colors.onTertiaryContainer else colors.onSurface,
                )
            }
        }
        PlayerChip(
            icon = R.drawable.ic_queue_music,
            text = stringResource(R.string.player_queue_position, index + 1, queueSize),
            onClick = onQueue,
        )
        outputName.value?.takeIf { settings.chips.output }?.let { name ->
            PlayerChip(icon = R.drawable.ic_headphones, text = name, onClick = { showSwitcher() })
        }
        if (inGroup) {
            val colors = MaterialTheme.colorScheme
            PlayerChip(
                icon = R.drawable.ic_group,
                text = if (groupName.isNotBlank()) "${stringResource(R.string.group_title)} · $groupName" else stringResource(R.string.group_title),
                onClick = onGroup,
                container = colors.secondaryContainer,
                content = colors.onSecondaryContainer,
            )
        }
        if (settings.chips.speed) {
            val groupSpeedText = stringResource(R.string.group_speed_disabled)
            val chipText = if (abs(pitch - 1f) >= MULTIPLIER_EPSILON) {
                stringResource(R.string.player_speed_and_pitch, formatSpeed(speed), formatSpeed(pitch))
            } else {
                stringResource(R.string.player_speed, formatSpeed(speed))
            }
            PlayerChip(
                icon = R.drawable.ic_speed,
                text = chipText,
                onClick = {
                    if (inGroup) {
                        core.postMessage(groupSpeedText)
                    } else {
                        speedOpen = true
                    }
                },
                modifier = Modifier.alpha(if (inGroup) DIMMED_ALPHA else 1f),
            )
            if (speedOpen) {
                SpeedPitchSheet(
                    speed = speed,
                    pitch = pitch,
                    pitchCorrection = settings.playModes.pitchCorrection,
                    onSpeedChange = { core.library.setSpeed(it.toDouble()) },
                    onPitchChange = { app.setPlaybackPitch(it) },
                    onPitchCorrectionChange = { checked ->
                        app.settings.update { it.copy(playModes = it.playModes.copy(pitchCorrection = checked)) }
                    },
                    onDismiss = { speedOpen = false },
                )
            }
        }
        if (settings.chips.sleep) Box {
            var customSleepOpen by remember { mutableStateOf(false) }
            PlayerChip(icon = R.drawable.ic_bedtime, text = sleepText(sleep), onClick = { sleepOpen = true })
            AppMenu(
                expanded = sleepOpen,
                onDismiss = { sleepOpen = false },
                entries = buildList {
                    add(MenuEntry(stringResource(R.string.player_sleep_cancel), onClick = { core.library.startSleepTimer(SleepModeView.OFF, 0) }))
                    for (minutes in SleepMinutes) {
                        add(
                            MenuEntry(
                                stringResource(R.string.player_sleep_minutes, minutes),
                                onClick = { core.library.startSleepTimer(SleepModeView.TIME, minutes) },
                            ),
                        )
                    }
                    add(MenuEntry(stringResource(R.string.player_sleep_custom), onClick = { customSleepOpen = true }))
                    add(MenuEntry(stringResource(R.string.player_sleep_end_song), onClick = { core.library.startSleepTimer(SleepModeView.END_OF_SONG, 0) }))
                    add(MenuEntry(stringResource(R.string.player_sleep_end_album), onClick = { core.library.startSleepTimer(SleepModeView.END_OF_ALBUM, 0) }))
                    add(MenuEntry(stringResource(R.string.player_sleep_end_queue), onClick = { core.library.startSleepTimer(SleepModeView.END_OF_QUEUE, 0) }))
                },
            )
            if (customSleepOpen) {
                CustomSleepTimerDialog(
                    onDismiss = { customSleepOpen = false },
                    onStart = { minutes ->
                        core.library.startSleepTimer(SleepModeView.TIME, minutes)
                        customSleepOpen = false
                    },
                )
            }
        }
        PlayModeChips(core, player)
        Spacer(Modifier.width(24.dp))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SpeedPitchSheet(
    speed: Float,
    pitch: Float,
    pitchCorrection: Boolean,
    onSpeedChange: (Float) -> Unit,
    onPitchChange: (Float) -> Unit,
    onPitchCorrectionChange: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
    ) {
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = stringResource(R.string.player_speed_pitch_title),
                style = MaterialTheme.typography.titleMedium,
                color = colors.onSurface,
            )
            MultiplierControl(
                label = stringResource(R.string.player_speed_label),
                value = speed,
                valueRange = SpeedRange,
                presets = SpeedPresets,
                decreaseDescription = stringResource(R.string.player_speed_decrease),
                increaseDescription = stringResource(R.string.player_speed_increase),
                onValueChange = onSpeedChange,
            )
            MultiplierControl(
                label = stringResource(R.string.player_pitch_label),
                value = pitch,
                valueRange = PitchRange,
                presets = PitchPresets,
                decreaseDescription = stringResource(R.string.player_pitch_decrease),
                increaseDescription = stringResource(R.string.player_pitch_increase),
                onValueChange = onPitchChange,
            )
            HorizontalDivider()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .clickable { onPitchCorrectionChange(!pitchCorrection) }
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.mode_pitch_correction),
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurface,
                )
                Switch(checked = pitchCorrection, onCheckedChange = null)
            }
        }
    }
}

@Composable
private fun MultiplierControl(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    presets: List<Float>,
    decreaseDescription: String,
    increaseDescription: String,
    onValueChange: (Float) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.titleSmall,
                color = colors.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = formatMultiplier(value),
                style = MaterialTheme.typography.titleSmall,
                color = colors.primary,
            )
            Spacer(Modifier.width(4.dp))
            TextButton(
                onClick = { onValueChange(1.0f) },
                enabled = abs(value - 1.0f) >= MULTIPLIER_EPSILON,
            ) {
                Text(stringResource(R.string.player_speed_pitch_reset))
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(
                onClick = { onValueChange(snapHundredths(value - MULTIPLIER_STEP, valueRange)) },
                enabled = value > valueRange.start + MULTIPLIER_EPSILON,
            ) {
                Icon(painterResource(R.drawable.ic_remove), contentDescription = decreaseDescription)
            }
            Slider(
                value = value.coerceIn(valueRange.start, valueRange.endInclusive),
                onValueChange = { onValueChange(snapHundredths(it, valueRange)) },
                valueRange = valueRange,
                modifier = Modifier.weight(1f),
            )
            IconButton(
                onClick = { onValueChange(snapHundredths(value + MULTIPLIER_STEP, valueRange)) },
                enabled = value < valueRange.endInclusive - MULTIPLIER_EPSILON,
            ) {
                Icon(painterResource(R.drawable.ic_add), contentDescription = increaseDescription)
            }
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for (preset in presets) {
                FilterChip(
                    selected = abs(value - preset) < MULTIPLIER_EPSILON,
                    onClick = { onValueChange(preset) },
                    label = { Text(stringResource(R.string.player_speed, formatSpeed(preset))) },
                )
            }
        }
    }
}

@Composable
private fun CustomSleepTimerDialog(
    onDismiss: () -> Unit,
    onStart: (Int) -> Unit,
) {
    var text by remember { mutableStateOf("") }
    val minutes = text.trim().toIntOrNull()?.takeIf { it in 1..MAX_CUSTOM_SLEEP_MINUTES }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.player_sleep_custom_title)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { input ->
                    if (input.length <= 4 && input.all { it.isDigit() }) text = input
                },
                label = { Text(stringResource(R.string.player_sleep_custom_minutes)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            )
        },
        confirmButton = {
            TextButton(
                onClick = { minutes?.let(onStart) },
                enabled = minutes != null,
                shapes = ButtonDefaults.shapes(),
            ) {
                Text(stringResource(R.string.action_start))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

private const val MAX_CUSTOM_SLEEP_MINUTES = 1440

@Composable
private fun sleepText(sleep: SleepView?): String = when (sleep?.mode) {
    null, SleepModeView.OFF -> stringResource(R.string.player_sleep_off)
    SleepModeView.TIME -> stringResource(R.string.player_sleep_on, formatDuration(sleep.remainingSeconds * 1000L))
    SleepModeView.END_OF_SONG -> stringResource(R.string.player_sleep_end_song)
    SleepModeView.END_OF_ALBUM -> stringResource(R.string.player_sleep_end_album)
    SleepModeView.END_OF_QUEUE -> stringResource(R.string.player_sleep_end_queue)
}

private val LosslessSuffixes = setOf("FLAC", "WAV", "ALAC", "AIFF", "APE", "WV")

/** True when the server transcodes the song for the limit or for the format. The rule is the one of the core. */
private fun StreamView.isTranscodedFor(row: QueueRow, quality: StreamQuality): Boolean =
    streamIsTranscoded(row.bitRate, quality.maxBitRate, row.suffix, quality.format.toCore()) && codec.isNotEmpty()

/**
 * The format chip, for example "FLAC 44.1 kHz" or "MP3 320 kbps". A transcoded stream shows the chosen format, or the format that
 * the server sends when the user chose the server default, and the note "(transcoded)", for example "Opus 128 kbps (transcoded)". It is null when nothing is known.
 */
@Composable
private fun formatText(row: QueueRow, stream: StreamView, transcoded: Boolean, format: TranscodeFormat): String? {
    if (transcoded) {
        val name = when (format) {
            TranscodeFormat.Mp3 -> "MP3"
            TranscodeFormat.Opus -> "Opus"
            TranscodeFormat.ServerDefault -> if (stream.codec == "opus") "Opus" else stream.codec.uppercase()
        }
        val kbps = (stream.bitRate + 500) / 1000
        return if (kbps > 0) {
            stringResource(R.string.player_format_transcoded, name, kbps)
        } else {
            stringResource(R.string.player_format_transcoded_unknown_rate, name)
        }
    }
    val name = row.suffix.ifEmpty { stream.codec }.uppercase()
    if (name.isEmpty()) return null
    val detail = if (name in LosslessSuffixes) {
        stream.sampleRate.takeIf { it > 0 }?.let {
            stringResource(R.string.player_format_khz, "%.1f".format(it / 1000.0).removeSuffix(".0"))
        }
    } else {
        val kbps = row.bitRate.takeIf { it > 0 } ?: (stream.bitRate / 1000).takeIf { it > 0 }
        kbps?.let { stringResource(R.string.player_format_kbps, it) }
    }
    return listOfNotNull(name, detail).joinToString(" ")
}

/** The queue in the expanded panel: the number, the title, and the length. A tap plays the song. */
@Composable
private fun QueueList(
    queue: List<QueueRow>,
    currentEntryId: ULong,
    onPlay: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val state = rememberLazyListState()
    val currentIndex = queue.indexOfFirst { it.entryId == currentEntryId }
    LaunchedEffect(currentEntryId) { if (currentIndex >= 0) state.scrollToItem(currentIndex) }
    LazyColumn(
        state = state,
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(28.dp))
            .background(colors.surfaceContainer)
            .padding(8.dp)
            .testTag(PlayerTags.Queue),
    ) {
        itemsIndexed(queue, key = { _, row -> row.entryId.toLong() }) { index, row ->
            val isCurrent = row.entryId == currentEntryId
            val nowPlaying = stringResource(R.string.queue_now_playing)
            PressSurface(
                onClick = { onPlay(index) },
                modifier = itemMotion()
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .nowPlayingState(nowPlaying.takeIf { isCurrent }),
                shapes = PressShapes(QueueRowRadius, QueueRowPressedRadius),
                color = if (isCurrent) colors.primaryContainer else Color.Unspecified,
                contentAlignment = Alignment.CenterStart,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = (index + 1).toString(),
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (isCurrent) colors.onPrimaryContainer else colors.onSurfaceVariant,
                        modifier = Modifier.width(36.dp),
                    )
                    Text(
                        text = row.song.title,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (isCurrent) colors.onPrimaryContainer else colors.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = formatDuration(row.song.durationMs),
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (isCurrent) colors.onPrimaryContainer else colors.onSurfaceVariant,
                    )
                }
            }
        }
    }
}
