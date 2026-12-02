// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PinRow
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.player.PlaybackActions

/** Test tags for [SelectionBar]. */
object SelectionTags {
    const val Bar = "selection-bar"
    const val Clear = "selection-clear"
    const val SelectAll = "selection-select-all"
    const val Play = "selection-play"
    const val Remove = "selection-remove"
    const val More = "selection-more"
}

/**
 * Holds the set of selected keys for multi-selection on a screen.
 * [active] is true while at least one item is selected.
 */
@Stable
class SelectionState<K> {
    var selected: Set<K> by mutableStateOf(emptySet())
        private set

    val active: Boolean
        get() = selected.isNotEmpty()

    val count: Int
        get() = selected.size

    fun isSelected(key: K): Boolean = key in selected

    fun toggle(key: K) {
        selected = if (key in selected) selected - key else selected + key
    }

    fun select(key: K) {
        if (key !in selected) selected = selected + key
    }

    fun selectAll(keys: Iterable<K>) {
        selected = keys.toSet()
    }

    fun clear() {
        if (selected.isNotEmpty()) selected = emptySet()
    }

    /** Returns the tap handler: toggles [key] in selection mode, or runs [onNormalClick] otherwise. */
    fun onClick(key: K, onNormalClick: () -> Unit): () -> Unit = {
        if (active) toggle(key) else onNormalClick()
    }

    /** Returns the hold handler: enters selection mode and selects [key], or toggles if already active. */
    fun onLongClick(key: K): () -> Unit = {
        if (active) toggle(key) else select(key)
    }
}

@Composable
fun <K> rememberSelectionState(): SelectionState<K> = remember { SelectionState() }

/**
 * Retains selected items from a [PagedList] across page evictions and supports selecting all items
 * across unloaded pages.
 */
@Stable
class PagedSelection<K, T>(
    private val list: PagedList<T>,
    private val selection: SelectionState<K>,
    private val scope: CoroutineScope,
    private val keyOf: (index: Int, item: T) -> K,
) {
    private val cache = HashMap<K, T>()

    /** Syncs [cache] with [selection.selected] and currently loaded rows in [list]. */
    fun sync() {
        val selected = selection.selected
        if (selected.isEmpty()) {
            cache.clear()
            return
        }
        cache.keys.retainAll(selected)
        if (cache.size < selected.size) {
            for (i in 0 until list.count) {
                val item = list[i] ?: continue
                val key = keyOf(i, item)
                if (key in selected) cache[key] = item
            }
        }
    }

    /** Currently selected items, including those whose pages were evicted from [list]. */
    val items: List<T>
        get() = selection.selected.mapNotNull { cache[it] }

    /** Loads all pages if needed and selects every item in [list]. */
    fun selectAll() {
        scope.launch {
            val all = list.allItems()
            val keys = cacheItems(all)
            selection.selectAll(keys)
        }
    }

    /** Caches [all] items and returns their keys (used when multiple lists share one selection). */
    fun cacheItems(all: List<T>): List<K> = all.mapIndexed { index, item ->
        val key = keyOf(index, item)
        cache[key] = item
        key
    }
}

@Composable
fun <K, T> rememberPagedSelection(
    list: PagedList<T>,
    selection: SelectionState<K>,
    keyOf: (index: Int, item: T) -> K,
): PagedSelection<K, T> {
    val scope = rememberCoroutineScope()
    val holder = remember(list, selection) { PagedSelection(list, selection, scope, keyOf) }
    holder.sync()
    return holder
}

/** Clears [selection] on system back while selection mode is active. */
@Composable
fun <K> SelectionBackHandler(selection: SelectionState<K>) {
    BackHandler(enabled = selection.active) { selection.clear() }
}

/** A circular check badge shown on selected cards and row covers. */
@Composable
fun SelectionCheckBadge(modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier = modifier
            .size(22.dp)
            .background(colors.primary, CircleShape)
            .border(1.5.dp, colors.surface, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_check),
            contentDescription = null,
            tint = colors.onPrimary,
            modifier = Modifier.size(14.dp),
        )
    }
}

/**
 * Material 3 contextual top bar shown while multi-selection is active.
 */
@Composable
fun SelectionBar(
    count: Int,
    onClear: () -> Unit,
    modifier: Modifier = Modifier,
    onSelectAll: (() -> Unit)? = null,
    onPlay: (() -> Unit)? = null,
    onPlayNext: (() -> Unit)? = null,
    onAddToQueue: (() -> Unit)? = null,
    onAddToPlaylist: (() -> Unit)? = null,
    onSaveAsPlaylist: (() -> Unit)? = null,
    favouriteState: Boolean? = null,
    onToggleFavourite: (() -> Unit)? = null,
    pinState: Boolean? = null,
    onTogglePin: (() -> Unit)? = null,
    removeLabel: String? = null,
    removeEnabled: Boolean = true,
    onRemove: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    var menuOpen by remember { mutableStateOf(false) }

    val overflowEntries = buildList {
        if (onPlayNext != null) {
            add(MenuEntry(stringResource(R.string.song_play_next), onClick = onPlayNext))
        }
        if (onAddToQueue != null) {
            add(MenuEntry(stringResource(R.string.song_add_to_queue), onClick = onAddToQueue))
        }
        if (onAddToPlaylist != null) {
            add(MenuEntry(stringResource(R.string.song_add_to_playlist), onClick = onAddToPlaylist))
        }
        if (onSaveAsPlaylist != null) {
            add(MenuEntry(stringResource(R.string.selection_save_as_playlist), onClick = onSaveAsPlaylist))
        }
        if (onToggleFavourite != null && favouriteState != null) {
            add(
                MenuEntry(
                    stringResource(if (favouriteState) R.string.song_unfavourite else R.string.song_favourite),
                    onClick = onToggleFavourite,
                ),
            )
        }
        if (onTogglePin != null && pinState != null) {
            add(
                MenuEntry(
                    stringResource(if (pinState) R.string.selection_unpin else R.string.pin_action),
                    onClick = onTogglePin,
                ),
            )
        }
        if (onRemove != null && removeLabel != null) {
            add(
                MenuEntry(
                    text = removeLabel,
                    onClick = onRemove,
                    dimmed = !removeEnabled,
                ),
            )
        }
    }

    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(colors.surfaceContainerHigh)
            .statusBarsPadding()
            .height(64.dp)
            .padding(horizontal = 12.dp)
            .testTag(SelectionTags.Bar),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(
            onClick = onClear,
            shapes = IconButtonDefaults.shapes(),
            modifier = Modifier.testTag(SelectionTags.Clear),
        ) {
            Icon(
                painterResource(R.drawable.ic_close),
                contentDescription = stringResource(R.string.selection_close),
            )
        }
        Text(
            text = stringResource(R.string.selection_count, count),
            style = MaterialTheme.typography.titleMedium,
            color = colors.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(horizontal = 8.dp),
        )
        if (onSelectAll != null) {
            IconButton(
                onClick = onSelectAll,
                shapes = IconButtonDefaults.shapes(),
                modifier = Modifier.testTag(SelectionTags.SelectAll),
            ) {
                Icon(
                    painterResource(R.drawable.ic_select_all),
                    contentDescription = stringResource(R.string.selection_select_all),
                )
            }
        }
        if (onPlay != null) {
            IconButton(
                onClick = onPlay,
                shapes = IconButtonDefaults.shapes(),
                modifier = Modifier.testTag(SelectionTags.Play),
            ) {
                Icon(
                    painterResource(R.drawable.ic_play_arrow),
                    contentDescription = stringResource(R.string.action_play),
                )
            }
        }
        // When only a remove/delete action exists in overflow, surface it directly as an icon button.
        if (onRemove != null && overflowEntries.size == 1 && removeLabel != null) {
            IconButton(
                onClick = onRemove,
                shapes = IconButtonDefaults.shapes(),
                modifier = Modifier
                    .testTag(SelectionTags.Remove)
                    .alpha(if (removeEnabled) 1f else DIMMED_ALPHA),
            ) {
                Icon(
                    painterResource(R.drawable.ic_delete),
                    contentDescription = removeLabel,
                )
            }
        } else if (overflowEntries.isNotEmpty()) {
            Box {
                IconButton(
                    onClick = { menuOpen = true },
                    shapes = IconButtonDefaults.shapes(),
                    modifier = Modifier.testTag(SelectionTags.More),
                ) {
                    Icon(
                        painterResource(R.drawable.ic_more_vert),
                        contentDescription = stringResource(R.string.action_more_options),
                    )
                }
                AppMenu(
                    expanded = menuOpen,
                    onDismiss = { menuOpen = false },
                    entries = overflowEntries,
                )
            }
        }
    }
}

/** Returns true when [items] is non-empty and every item is starred. */
fun <T> allItemsStarred(items: List<T>, isStarred: (T) -> Boolean): Boolean =
    items.isNotEmpty() && items.all(isStarred)

/** Returns true when [ids] is non-empty and every id is present in [pinnedIds]. */
fun allIdsPinned(ids: List<String>, pinnedIds: Set<String>): Boolean =
    ids.isNotEmpty() && ids.all { it in pinnedIds }

/** Returns unique row indices sorted descending so sequential removals do not shift remaining indices. */
fun indicesToRemoveDescending(indices: Iterable<Int>): List<Int> =
    indices.distinct().sortedDescending()

/** Collects song IDs across multiple [filters] in order. */
suspend fun collectSongIds(
    filters: List<ListFilter>,
    fetch: suspend (ListFilter) -> List<String>,
): List<String> = filters.flatMap { fetch(it) }

/** Pins all unpinned items in [items], or unpins all if every item is already pinned. */
fun batchPin(
    core: CoreSession,
    items: List<Pair<PinKindView, String>>,
    pinMap: Map<Pair<PinKindView, String>, PinRow>,
) {
    if (items.isEmpty()) return
    val allPinned = items.all { it in pinMap }
    if (allPinned) {
        items.forEach { (kind, id) -> core.library.unpin(kind, id) }
    } else {
        items.filter { it !in pinMap }.forEach { (kind, id) -> core.library.pin(kind, id) }
    }
}

/** Sets favourite state for every id in [ids]. */
fun batchFavourite(
    actions: PlaybackActions,
    kind: MarkKind,
    ids: List<String>,
    favourite: Boolean,
) {
    ids.forEach { id -> actions.setFavourite(kind, id, favourite) }
}
