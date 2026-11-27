// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

/** The start of a section of a list that is sorted by name: its letter and the offset of its first row. */
data class Section(val letter: String, val offset: Int)

/**
 * The items of a list that has [rowCount] rows and the letter headers of [sections]. A header is an item of its own, and it comes
 * before the first row of its section. The core gives the sections (the section index), so the layout does not depend on the rows
 * that are loaded. Without sections the items are the rows.
 *
 * An item index here does not count the items that a screen puts before the list (the title). The screen adds them.
 */
class ListLayout(val rowCount: Int, sections: List<Section> = emptyList()) {
    /** The sections that start inside the list. A section at or after the end of the list is stale and is left out. */
    val sections: List<Section> = sections.filter { it.offset in 0 until rowCount }

    /** The item index of each header, in order. */
    private val headerItems = IntArray(this.sections.size) { this.sections[it].offset + it }

    /** The number of items: the rows and the headers. */
    val itemCount: Int get() = rowCount + headerItems.size

    /** The number of the section whose header is the item at [item], or -1 when the item is a row. */
    fun headerAt(item: Int): Int = headerItems.binarySearch(item).let { if (it >= 0) it else -1 }

    /** The row that the item at [item] shows. Call this for an item that is not a header. */
    fun rowAt(item: Int): Int = item - headersBefore(item)

    /** The item index of the row at [row]. */
    fun itemOfRow(row: Int): Int = row + sections.count { it.offset <= row }

    /** The letter of the section that holds the item at [item], or `null` when the list has no sections. */
    fun letterAt(item: Int): String? {
        val count = headersBefore(item + 1)
        return if (count == 0) sections.firstOrNull()?.letter else sections[count - 1].letter
    }

    /** The key of the item at [item]: the offset of a row, and a text with the place of a header. The keys of a list are unique. */
    fun key(item: Int): Any = if (headerAt(item) >= 0) "section-$item" else rowAt(item)

    /** The number of headers that sit before the item at [item]. */
    private fun headersBefore(item: Int): Int {
        var low = 0
        var high = headerItems.size
        while (low < high) {
            val middle = (low + high) ushr 1
            if (headerItems[middle] < item) low = middle + 1 else high = middle
        }
        return low
    }
}
