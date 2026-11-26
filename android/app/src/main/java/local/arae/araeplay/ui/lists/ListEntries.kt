// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.lists

/** What a list shows between the rows: a letter, or a row with its place in the list. */
internal sealed interface ListEntry<out T> {
    /** A letter header. [index] is the place of the row that starts the section, so the key of the header is unique. */
    data class Letter(val letter: String, val index: Int) : ListEntry<Nothing>

    data class Item<T>(val row: T, val index: Int) : ListEntry<T>
}

/**
 * The rows with a letter header where a section starts. A header is emitted only when the section of a row
 * differs from the section of the row before it. A list that is not sorted by name has no letters.
 */
internal fun <T> listEntries(rows: List<T>, sections: Boolean, section: (T) -> String): List<ListEntry<T>> {
    val entries = ArrayList<ListEntry<T>>(rows.size + if (sections) SECTION_ESTIMATE else 0)
    var last: String? = null
    rows.forEachIndexed { index, row ->
        if (sections) {
            val letter = section(row)
            if (letter != last) entries += ListEntry.Letter(letter, index)
            last = letter
        }
        entries += ListEntry.Item(row, index)
    }
    return entries
}

/**
 * The key of an entry in a LazyColumn or a LazyVerticalGrid. A header uses its place in the list, and a row uses [item],
 * which returns the id of the row. The keys of one list are unique, because each row is listed once and each header
 * has the place of its own row.
 */
internal fun <T> ListEntry<T>.key(item: (T) -> Any): Any = when (this) {
    is ListEntry.Letter -> "section-$index"
    is ListEntry.Item -> item(row)
}

private const val SECTION_ESTIMATE = 27
