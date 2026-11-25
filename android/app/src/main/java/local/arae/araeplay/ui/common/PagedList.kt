// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import local.arae.araeplay.data.CoreSession

/** One range of a list and the number of all rows of the list. */
data class ListPage<T>(val rows: List<T>, val total: Int)

/**
 * A list that reads its rows page by page from the core (RUST_PLAN.md, section 4.2: library lists are pulled in pages).
 * The first page loads at once. A screen calls [LoadMoreEffect] in each row, and the list loads the next page
 * when the user comes near the end. The state is Compose state: a screen reads it and recomposes.
 */
class PagedList<T>(
    private val scope: CoroutineScope,
    private val pageSize: Int = PAGE_SIZE,
    private val load: suspend (offset: Int, limit: Int) -> ListPage<T>,
) {
    /** The rows that were read so far, in the order of the list. */
    var rows: List<T> by mutableStateOf(emptyList())
        private set

    /** The number of all rows of the list. `null` until the first page arrived. */
    var total: Int? by mutableStateOf(null)
        private set

    /** A page is being read. */
    var loading: Boolean by mutableStateOf(false)
        private set

    /** The last read failed. [retry] reads again. */
    var failed: Boolean by mutableStateOf(false)
        private set

    private var job: Job? = null
    private var generation = 0

    init {
        loadMore()
    }

    /** True when the rows that were read are all rows of the list. */
    val complete: Boolean get() = total?.let { rows.size >= it } ?: false

    /** True when the row at [index] is near the end of the rows that were read. A screen that shows such a row reads the next page. */
    fun isNearEnd(index: Int): Boolean = index >= rows.size - PREFETCH_DISTANCE

    /** Read the next page. This does nothing while a page loads, after a failure, and at the end of the list. */
    fun loadMore() {
        if (job?.isActive == true || failed || complete) return
        val start = rows.size
        val current = generation
        loading = true
        job = scope.launch {
            val result = runCatching { load(start, pageSize) }
            if (current != generation) return@launch
            result.onSuccess { page ->
                rows = rows + page.rows
                total = page.total
                failed = false
            }.onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
            loading = false
        }
    }

    /** Read the failed page again. */
    fun retry() {
        failed = false
        loadMore()
    }

    /** The list is another list now (a new sort order or a new filter). Drop the rows and read the first page. */
    fun reset() {
        generation++
        job?.cancel()
        rows = emptyList()
        total = null
        failed = false
        loading = false
        loadMore()
    }

    /**
     * The library changed. Read the rows that the screen has again and replace them in place, so the scroll position stays.
     * The list reads at least one page, so a list that was empty can fill.
     */
    fun refresh() {
        generation++
        job?.cancel()
        val current = generation
        val count = maxOf(rows.size, pageSize)
        loading = true
        job = scope.launch {
            val result = runCatching { load(0, count) }
            if (current != generation) return@launch
            result.onSuccess { page ->
                rows = page.rows
                total = page.total
                failed = false
            }.onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
            loading = false
        }
    }

    private companion object {
        const val PAGE_SIZE = 100

        /** The list loads the next page when the screen shows a row that is this near to the last row. */
        const val PREFETCH_DISTANCE = 20
    }
}

/** Call this in the composition of the row at [index]. Near the end of the list, it reads the next page. */
@Composable
fun LoadMoreEffect(list: PagedList<*>, index: Int) {
    if (list.isNearEnd(index)) {
        LaunchedEffect(index, list.rows.size) { list.loadMore() }
    }
}

/** Reads the library lists again each time the library cache changes (a sync adds rows, a play changes a count). */
fun ViewModel.reloadOnLibraryChange(core: CoreSession, reload: suspend () -> Unit) {
    val start = core.libraryRevision.value
    viewModelScope.launch {
        core.libraryRevision.collectLatest { revision -> if (revision != start) reload() }
    }
}
