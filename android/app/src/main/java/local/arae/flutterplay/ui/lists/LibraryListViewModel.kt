// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.ListKind
import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.core.defaultSortOrder
import local.arae.flutterplay.core.effectiveSort
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.Section
import local.arae.flutterplay.ui.common.reloadOnLibraryChange

/**
 * The state of a list screen: the rows (in pages), the sort order, and the text filter.
 * [kind] names the list for the section index (the letters of the sections). [sortScope] names the list for the sort menu. It is `null` for a list that has no sort order.
 * [fetch] reads a range of the list for a filter. [baseFilter] has the part of the filter that the screen fixes (an artist, a genre).
 */
class LibraryListViewModel<T>(
    private val core: CoreSession,
    kind: ListKind,
    val sortScope: SortScope?,
    initialBaseFilter: ListFilter = ListFilter(),
    initialSort: SortOrder? = null,
    private val onSortSaved: (SortScope, SortOrder) -> Unit = { _, _ -> },
    private val fetch: suspend (filter: ListFilter, offset: Int, limit: Int) -> ListPage<T>,
) : ViewModel() {
    var baseFilter: ListFilter by mutableStateOf(initialBaseFilter)
        private set

    /** The order that the user chose. `null` when the list has no sort order. */
    var sort: SortOrder? by mutableStateOf(
        sortScope?.let { scope ->
            initialSort?.let { effectiveSort(scope, it) } ?: defaultSortOrder(scope)
        },
    )
        private set

    /** The text that the rows shall contain. Empty means no filter. */
    var filterText: String by mutableStateOf("")
        private set

    /** The filter field shows. */
    var filterOpen: Boolean by mutableStateOf(false)
        private set

    /** True while a pull-to-refresh library sync is running. */
    var refreshing: Boolean by mutableStateOf(false)
        private set

    val list = PagedList(
        scope = viewModelScope,
        loadSections = { core.library.sections(kind, currentFilter()).map { Section(it.letter, it.offset) } },
    ) { offset, limit -> fetch(currentFilter(), offset, limit) }

    private var filterJob: Job? = null

    init {
        reloadOnLibraryChange(core) { list.refresh() }
    }

    /** The filter of the rows on the screen (the sort and the text included). */
    fun currentFilter() = core.visible(baseFilter.copy(sort = sort, text = filterText))

    fun chooseSort(order: SortOrder) {
        if (order == sort) return
        sort = order
        sortScope?.let { onSortSaved(it, order) }
        list.reset()
    }

    fun updateBaseFilter(filter: ListFilter) {
        if (filter == baseFilter) return
        baseFilter = filter
        list.reset()
    }

    fun changeFilterText(text: String) {
        filterText = text
        filterJob?.cancel()
        filterJob = viewModelScope.launch {
            delay(FILTER_DELAY_MS)
            list.reset()
        }
    }

    fun toggleFilter() {
        filterOpen = !filterOpen
        if (!filterOpen && filterText.isNotEmpty()) changeFilterText("")
    }

    /** Ask the core to sync the library from the server; [reloadOnLibraryChange] refreshes [list]. */
    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                core.syncLibraryAndWait(rescan = false)
            } finally {
                refreshing = false
            }
        }
    }

    private companion object {
        /** The filter starts when the user did not type for this time. */
        const val FILTER_DELAY_MS = 300L
    }
}
