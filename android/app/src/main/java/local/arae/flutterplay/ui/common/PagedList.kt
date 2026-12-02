// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.perf.PerfTimings
import kotlin.math.abs

/** One range of a list and the number of all rows of the list. */
data class ListPage<T>(val rows: List<T>, val total: Int)

/**
 * A list that reads its rows page by page from the core (RUST_PLAN.md, section 4.2: library lists are pulled in pages).
 * The list has random access. After the first page it knows the number of all rows, and a screen shows a placeholder
 * for each row that is not loaded. A screen calls [PageEffect] in each row. The effect reads the page that holds the row, and the
 * next page or the page before when the row is near the edge of its page. The pages stay in a map by their index.
 * A read for a page that the screen does not need any more (the user dragged far) is cancelled.
 *
 * [loadSections] gives the section index of the list (the first row of each letter). It is read together with the first page,
 * so the letter headers and the rows come in one step. The state is Compose state: a screen reads it and recomposes.
 */
class PagedList<T>(
    private val scope: CoroutineScope,
    private val pageSize: Int = PAGE_SIZE,
    private val loadSections: (suspend () -> List<Section>)? = null,
    private val loadDispatcher: CoroutineDispatcher = Dispatchers.Default,
    private val maxCachedPages: Int = MAX_CACHED_PAGES,
    private val load: suspend (offset: Int, limit: Int) -> ListPage<T>,
) {
    private var pages by mutableStateOf<Map<Int, List<T>>>(emptyMap())

    /** The items of the list: its rows and its letter headers. Empty until the first page arrived. */
    var layout: ListLayout by mutableStateOf(ListLayout(0))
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

    private val jobs = HashMap<Int, Job>()
    private var refreshJob: Job? = null
    private var generation = 0
    private var focus = 0

    init {
        loadFirst()
    }

    /** The number of rows, loaded or not. */
    val count: Int get() = total ?: 0

    /** The row at [index], or `null` when its page is not loaded. */
    operator fun get(index: Int): T? = pages[index / pageSize]?.getOrNull(index % pageSize)

    /** The rows that are loaded without a gap from the start of the list. */
    val rows: List<T>
        get() = buildList {
            var page = 0
            while (true) addAll(pages[page++] ?: break)
        }

    /** Returns all rows across every page, fetching any pages not currently in memory. */
    suspend fun allItems(): List<T> {
        val n = total ?: return emptyList()
        if (n == 0) return emptyList()
        val pageCount = (n + pageSize - 1) / pageSize
        val snapshot = pages
        val missing = (0 until pageCount).filter { it !in snapshot }
        val fetched = if (missing.isEmpty()) {
            emptyMap()
        } else {
            withContext(loadDispatcher) {
                missing.associateWith { page -> load(page * pageSize, pageSize).rows }
            }
        }
        return buildList(n) {
            for (page in 0 until pageCount) {
                addAll(snapshot[page] ?: fetched[page].orEmpty())
            }
        }
    }

    /** True when the screen shall call [request] for the row at [index]: the row is not loaded, or it is near the edge of a page that is not. */
    fun needs(index: Int): Boolean {
        val page = index / pageSize
        val within = index % pageSize
        return get(index) == null ||
            (within >= pageSize - PREFETCH_DISTANCE && missing(page + 1)) ||
            (within < PREFETCH_DISTANCE && missing(page - 1))
    }

    /** Read the page that holds the row at [index], and the neighbour page when the row is near it. Pages that are far from the row stop. */
    fun request(index: Int) {
        val all = total ?: return
        if (failed || all == 0) return
        val page = index.coerceIn(0, all - 1) / pageSize
        val within = index % pageSize
        focus = page
        jobs.keys.filter { abs(it - page) > 1 }.forEach { jobs.remove(it)?.cancel() }
        start(page)
        if (within >= pageSize - PREFETCH_DISTANCE) start(page + 1)
        if (within < PREFETCH_DISTANCE) start(page - 1)
    }

    /**
     * Move the row at [from] so that it ends at [to], in the pages that are loaded. The screen shows the new order at once, before the core
     * has stored it. Nothing changes when a row between the two places is not loaded: the next [refresh] shows the order.
     */
    fun move(from: Int, to: Int) {
        val low = minOf(from, to)
        val window = (low..maxOf(from, to)).map { get(it) ?: return }
        val changed = pages.toMutableMap()
        window.moved(from - low, to - low).forEachIndexed { offset, row ->
            val index = low + offset
            changed[index / pageSize] = changed.getValue(index / pageSize).toMutableList().also { it[index % pageSize] = row }
        }
        pages = changed
    }

    /** Read the failed page again. */
    fun retry() {
        failed = false
        if (total == null) loadFirst() else request(focus * pageSize)
    }

    /** The list is another list now (a new sort order or a new filter). Drop the rows and read the first page. */
    fun reset() {
        cancelAll()
        pages = emptyMap()
        layout = ListLayout(0)
        total = null
        failed = false
        focus = 0
        loadFirst()
    }

    /**
     * The library changed. Read the pages around the place that the screen shows, and the section index, again. The old rows stay on the
     * screen until the new ones arrive, then they are replaced in one step, so the scroll position stays and no placeholder shows.
     * Other pages are dropped. They load again when the screen needs them.
     */
    fun refresh() {
        cancelAll()
        val current = generation
        val wanted = (focus - 1..focus + 1).filter { it >= 0 }
        loading = true
        refreshJob = scope.launch {
            val result = runCatching {
                coroutineScope {
                    val sections = async {
                        loadSections?.let { fn ->
                            PerfTimings.traceCall("PagedList.loadSections") { withContext(loadDispatcher) { fn() } }
                        }.orEmpty()
                    }
                    val read = wanted.map { page ->
                        async {
                            page to PerfTimings.traceCall("PagedList.load") {
                                withContext(loadDispatcher) { load(page * pageSize, pageSize) }
                            }
                        }
                    }.awaitAll()
                    Triple(sections.await(), read.associate { it }, read.first().second.total)
                }
            }
            if (current != generation) return@launch
            result.onSuccess { (sections, read, rows) ->
                pages = read.mapValues { it.value.rows }
                apply(rows, sections)
                failed = false
            }.onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
            loading = false
        }
    }

    private fun loadFirst() {
        val current = generation
        loading = true
        jobs[0] = scope.launch {
            val result = runCatching {
                coroutineScope {
                    val sections = async {
                        loadSections?.let { fn ->
                            PerfTimings.traceCall("PagedList.loadSections") { withContext(loadDispatcher) { fn() } }
                        }.orEmpty()
                    }
                    val page = PerfTimings.traceCall("PagedList.load") {
                        withContext(loadDispatcher) { load(0, pageSize) }
                    }
                    page to sections.await()
                }
            }
            if (current != generation) return@launch
            result.onSuccess { (page, sections) ->
                pages = mapOf(0 to page.rows)
                apply(page.total, sections)
                failed = false
            }.onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
            jobs.remove(0)
            loading = jobs.isNotEmpty()
        }
    }

    private fun start(page: Int) {
        val rows = total ?: return
        if (page < 0 || page * pageSize >= rows || pages.containsKey(page) || jobs.containsKey(page)) return
        val current = generation
        loading = true
        jobs[page] = scope.launch {
            val result = runCatching {
                PerfTimings.traceCall("PagedList.load") {
                    withContext(loadDispatcher) { load(page * pageSize, pageSize) }
                }
            }
            if (current != generation) return@launch
            result.onSuccess { read ->
                pages = evictDistantPages(pages + (page to read.rows))
                if (read.total != total) apply(read.total, layout.sections)
            }.onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
            jobs.remove(page)
            loading = jobs.isNotEmpty()
        }
    }

    private fun missing(page: Int): Boolean {
        val rows = total ?: return false
        return page >= 0 && page * pageSize < rows && !pages.containsKey(page)
    }

    private fun evictDistantPages(current: Map<Int, List<T>>): Map<Int, List<T>> {
        val limit = maxCachedPages.coerceAtLeast(1)
        if (current.size <= limit) return current
        val keep = current.keys
            .sortedWith(compareBy<Int> { abs(it - focus) }.thenBy { it })
            .take(limit)
            .toSet()
        return current.filterKeys { it in keep }
    }

    private fun apply(rows: Int, sections: List<Section>) {
        total = rows
        layout = ListLayout(rows, sections)
    }

    private fun cancelAll() {
        generation++
        refreshJob?.cancel()
        jobs.values.forEach { it.cancel() }
        jobs.clear()
    }

    private companion object {
        const val PAGE_SIZE = 100

        /** Maximum number of pages kept in memory before distant pages are evicted. */
        const val MAX_CACHED_PAGES = 12

        /** The list reads the next page or the page before when the screen shows a row that is this near the edge of its page. */
        const val PREFETCH_DISTANCE = 20
    }
}

/** Call this in the composition of the row at [index]. It reads the page of the row when the page is not loaded. */
@Composable
fun PageEffect(list: PagedList<*>, index: Int) {
    if (list.needs(index)) {
        LaunchedEffect(index, list.total) { list.request(index) }
    }
}

/**
 * Reads the library lists again each time the library cache changes (a sync adds rows, a play changes a count),
 * and each time the app enters or leaves offline mode (the lists then show other rows).
 */
fun ViewModel.reloadOnLibraryChange(core: CoreSession, reload: suspend () -> Unit) {
    val startRevision = core.libraryRevision.value
    val startMode = core.playableOnly.value
    viewModelScope.launch {
        combine(core.libraryRevision, core.playableOnly) { revision, mode -> revision to mode }
            .collectLatest { (revision, mode) -> if (revision != startRevision || mode != startMode) reload() }
    }
}
