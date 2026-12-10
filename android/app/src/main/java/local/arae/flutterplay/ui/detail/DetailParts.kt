// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import androidx.compose.material3.MenuAnchorPosition
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.AppMenu
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalIconToggleButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SplitButtonDefaults
import androidx.compose.material3.SplitButtonLayout
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.LocalPlaybackFacts
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.lists.SEPARATOR

private val HeroShape = RoundedCornerShape(bottomStart = 44.dp, bottomEnd = 44.dp)
private const val HERO_ASPECT = 1.15f
private const val HERO_SCRIM_ALPHA = 0.45f
private val HeroScrimFade = 24.dp

/**
 * Pull-to-refresh container for edge-to-edge detail screens whose [DetailHero] draws under the status bar.
 * Offsets the refresh indicator by [statusBarsPadding] so it remains visible below the system bar.
 */
@Composable
fun DetailPullToRefreshBox(
    isRefreshing: Boolean,
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val state = rememberPullToRefreshState()
    PullToRefreshBox(
        isRefreshing = isRefreshing,
        onRefresh = onRefresh,
        state = state,
        modifier = modifier,
        indicator = {
            PullToRefreshDefaults.Indicator(
                state = state,
                isRefreshing = isRefreshing,
                modifier = Modifier.align(Alignment.TopCenter).statusBarsPadding(),
            )
        },
        content = content,
    )
}

/**
 * The big cover at the top of a detail screen, with rounded bottom corners (ANDROID_DESIGN.md, section 7.6).
 * The back button and [actions] lie on the cover.
 */
@Composable
fun DetailHero(coverArtId: String, onBack: () -> Unit, modifier: Modifier = Modifier, actions: @Composable BoxScope.() -> Unit = {}) {
    Box(modifier = modifier.fillMaxWidth()) {
        CoverImage(
            coverArtId = coverArtId,
            width = LocalConfiguration.current.screenWidthDp.dp,
            modifier = Modifier.fillMaxWidth().aspectRatio(HERO_ASPECT),
            shape = HeroShape,
        )
        HeroScrim()
        HeroButton(
            onClick = onBack,
            icon = R.drawable.ic_arrow_back,
            description = R.string.action_back,
            modifier = Modifier.align(Alignment.TopStart).statusBarsPadding(),
        )
        actions()
    }
}

/** Top-down gradient over the status bar area so white status bar icons stay legible on bright covers. */
@Composable
private fun HeroScrim() {
    val density = LocalDensity.current
    val statusBarPx = WindowInsets.statusBars.getTop(density)
    if (statusBarPx <= 0) return
    val scrimHeight = with(density) { statusBarPx.toDp() } + HeroScrimFade
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(scrimHeight)
            .background(
                Brush.verticalGradient(
                    colors = listOf(
                        Color.Black.copy(alpha = HERO_SCRIM_ALPHA),
                        Color.Transparent,
                    ),
                ),
            ),
    )
}

/** A round button on the cover. The scrim keeps the icon readable on any cover. */
@Composable
fun HeroButton(onClick: () -> Unit, icon: Int, @StringRes description: Int, modifier: Modifier = Modifier) {
    IconButton(
        onClick = onClick,
        shapes = IconButtonDefaults.shapes(),
        modifier = modifier.padding(12.dp).size(40.dp).background(Color.Black.copy(alpha = SCRIM_ALPHA), CircleShape),
    ) {
        Icon(painterResource(icon), contentDescription = stringResource(description), tint = Color.White)
    }
}

private const val SCRIM_ALPHA = 0.4f

/** The menu button on the cover. */
@Composable
fun BoxScope.HeroMenu(entries: List<MenuEntry>) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = Modifier.align(Alignment.TopEnd).statusBarsPadding()) {
        HeroButton(onClick = { expanded = true }, icon = R.drawable.ic_more_vert, description = R.string.action_more_options)
        AppMenu(expanded = expanded, onDismiss = { expanded = false }, entries = entries, anchor = MenuAnchorPosition.Below)
    }
}

/** The title of a detail screen and the line under it. */
@Composable
fun DetailTitle(title: String, meta: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin, vertical = 16.dp)) {
        Text(
            text = title,
            style = MaterialTheme.typography.headlineMedium,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onSurface,
        )
        if (meta.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Text(text = meta, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** The parts of a meta line, joined with the separator. */
fun metaLine(vararg parts: String?): String = parts.filterNot { it.isNullOrEmpty() }.joinToString(SEPARATOR)

/** The split button "Play". The arrow opens the menu with "Play next" and "Add to queue". */
@Composable
fun PlaySplitButton(
    onPlay: () -> Unit,
    onPlayNext: () -> Unit,
    onAddToQueue: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }
    val height = SplitButtonDefaults.MediumContainerHeight
    Box(modifier = modifier) {
        SplitButtonLayout(
            leadingButton = {
                SplitButtonDefaults.LeadingButton(
                    onClick = onPlay,
                    modifier = Modifier.heightIn(min = height),
                    shapes = SplitButtonDefaults.leadingButtonShapesFor(height),
                    contentPadding = SplitButtonDefaults.leadingButtonContentPaddingFor(height),
                ) {
                    Icon(painterResource(R.drawable.ic_play_arrow), contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.action_play))
                }
            },
            trailingButton = {
                SplitButtonDefaults.TrailingButton(
                    checked = expanded,
                    onCheckedChange = { expanded = it },
                    modifier = Modifier.heightIn(min = height),
                    shapes = SplitButtonDefaults.trailingButtonShapesFor(height),
                    contentPadding = SplitButtonDefaults.trailingButtonContentPaddingFor(height),
                ) {
                    Icon(
                        painterResource(R.drawable.ic_keyboard_arrow_down),
                        contentDescription = stringResource(R.string.action_play_options),
                    )
                }
            },
        )
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = listOf(
                MenuEntry(stringResource(R.string.song_play_next), onClick = onPlayNext),
                MenuEntry(stringResource(R.string.song_add_to_queue), onClick = onAddToQueue),
            ),
        )
    }
}

private val ActionShape = RoundedCornerShape(16.dp)
private val ActionPressedShape = RoundedCornerShape(10.dp)

/** A toggle button of the action row: a tonal square with an icon. */
@Composable
fun ActionToggle(checked: Boolean, onChange: (Boolean) -> Unit, icon: Int, @StringRes description: Int) {
    FilledTonalIconToggleButton(
        checked = checked,
        onCheckedChange = onChange,
        shapes = IconButtonDefaults.toggleableShapes(shape = ActionShape, pressedShape = ActionPressedShape, checkedShape = ActionShape),
        colors = IconButtonDefaults.filledTonalIconToggleButtonColors(
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            checkedContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        ),
        modifier = Modifier.size(56.dp),
    ) {
        Icon(painterResource(icon), contentDescription = stringResource(description))
    }
}

/** The shuffle button for the songs of a list. It turns the shuffle mode on and plays a random song of the list. */
@Composable
fun ShuffleListButton(filter: ListFilter, sourceLabel: String? = null) {
    val actions = LocalPlaybackActions.current
    val on = LocalPlaybackFacts.current.shuffle
    ActionToggle(checked = on, onChange = { actions.shuffleList(filter, sourceLabel = sourceLabel) }, icon = R.drawable.ic_shuffle, description = R.string.action_shuffle)
}

/** The split button "Play" for the songs of a list: [filter] names the list. */
@Composable
fun PlayListButton(filter: ListFilter, modifier: Modifier = Modifier, sourceLabel: String? = null) {
    val actions = LocalPlaybackActions.current
    val core = LocalCore.current
    val scope = rememberCoroutineScope()
    PlaySplitButton(
        onPlay = { actions.playList(filter, sourceLabel = sourceLabel) },
        onPlayNext = { scope.launch { runCatching { core.library.queueListNext(core.visible(filter)) } } },
        onAddToQueue = { scope.launch { runCatching { core.library.queueListEnd(core.visible(filter)) } } },
        modifier = modifier,
    )
}

/** The action row: [content] is a row of the buttons. */
@Composable
fun ActionRow(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Row(
        modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin).padding(bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) { content() }
}

/** The length of a list of songs as "41 min". */
@Composable
fun minutesText(durationMs: Long): String {
    val minutes = ((durationMs + HALF_MINUTE_MS) / MINUTE_MS).coerceAtLeast(if (durationMs > 0) 1 else 0)
    return stringResource(R.string.duration_minutes, minutes.toInt())
}

private const val MINUTE_MS = 60_000L
private const val HALF_MINUTE_MS = 30_000L
