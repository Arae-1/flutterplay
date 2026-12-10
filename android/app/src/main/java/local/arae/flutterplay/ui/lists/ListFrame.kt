// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.compose.material3.IconButtonDefaults
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.AppMenu
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import local.arae.flutterplay.R
import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.core.sortChoices
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.TopRow

/**
 * The frame of a list screen (ANDROID_DESIGN.md, section 7.4): the back arrow, the sort button, and the search button in the
 * top row, and under it the filter field when the user opened it. [actions] are buttons of the screen before the sort button.
 * [content] is the list.
 */
@Composable
fun <T> ListFrame(
    model: LibraryListViewModel<T>,
    onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    selectionBar: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        if (selectionBar != null) {
            selectionBar()
        } else {
            TopRow(onBack = onBack) {
                actions()
                val scope = model.sortScope
                val sort = model.sort
                if (scope != null && sort != null) {
                    SortButton(scope = scope, sort = sort, onChoose = model::chooseSort)
                }
                IconButton(onClick = model::toggleFilter, shapes = IconButtonDefaults.shapes()) {
                    Icon(
                        painterResource(if (model.filterOpen) R.drawable.ic_close else R.drawable.ic_search),
                        contentDescription = stringResource(if (model.filterOpen) R.string.action_close_filter else R.string.action_filter),
                    )
                }
            }
        }
        if (model.filterOpen) {
            FilterField(text = model.filterText, onChange = model::changeFilterText)
        }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) { content() }
    }
}

@Composable
private fun FilterField(text: String, onChange: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    TextField(
        value = text,
        onValueChange = onChange,
        singleLine = true,
        shape = CircleShape,
        placeholder = { Text(stringResource(R.string.filter_hint)) },
        colors = TextFieldDefaults.colors(
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            disabledIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).focusRequester(focus),
    )
}

/** The button with the menu of the sort fields. A tap on the field that is on changes the direction. */
@Composable
internal fun SortButton(
    scope: SortScope,
    sort: SortOrder,
    onChoose: (SortOrder) -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = modifier) {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_sort), contentDescription = stringResource(R.string.action_sort))
        }
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = sortChoices(scope).map { field ->
                val selected = field == sort.field
                MenuEntry(
                    text = stringResource(sortLabel(field)),
                    selected = selected,
                    icon = {
                        Icon(
                            painterResource(if (sort.descending) R.drawable.ic_arrow_downward else R.drawable.ic_arrow_upward),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                        )
                    },
                    onClick = {
                        onChoose(
                            if (selected) {
                                sort.copy(descending = !sort.descending)
                            } else {
                                SortOrder(field = field, descending = field !in AscendingFields)
                            },
                        )
                    },
                )
            },
        )
    }
}

/** The fields that start with the smallest value. The other fields (a count, a year, a date) start with the largest. */
private val AscendingFields = setOf("name", "title", "artist", "album", "order", "relevance")

/** The label of a sort field of the core. */
@StringRes
private fun sortLabel(field: String): Int = when (field) {
    "name" -> R.string.sort_name
    "title" -> R.string.sort_title
    "artist" -> R.string.sort_artist
    "album" -> R.string.sort_album
    "year" -> R.string.sort_year
    "added" -> R.string.sort_added
    "plays" -> R.string.sort_plays
    "rating" -> R.string.sort_rating
    "albums" -> R.string.sort_albums
    "songs" -> R.string.sort_songs
    "duration" -> R.string.sort_duration
    "changed" -> R.string.sort_changed
    "order" -> R.string.sort_order
    "relevance" -> R.string.sort_relevance
    "time" -> R.string.sort_time
    else -> R.string.sort_name
}
