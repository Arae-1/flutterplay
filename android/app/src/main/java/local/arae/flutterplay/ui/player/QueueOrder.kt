// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.QueueRow

/**
 * The songs after the current song, in the order in which they play.
 * [ids] is the order that the core sends (`upNext`). With the shuffle on, the core order is the only true order.
 * Without the shuffle, the rows after the current row are the fallback for the time before the first order arrives.
 */
internal fun upNextRows(queue: List<QueueRow>, ids: List<ULong>, currentId: ULong, shuffle: Boolean): List<QueueRow> {
    val byId = queue.associateBy { it.entryId }
    val ordered = ids.mapNotNull { byId[it] }
    if (ordered.isNotEmpty() || ids.isNotEmpty() || shuffle) return ordered
    val at = queue.indexOfFirst { it.entryId == currentId }
    return if (at >= 0) queue.drop(at + 1) else queue
}

/**
 * The rows that the expanded panel of the player shows. Without the shuffle, these are all rows in list order.
 * With the shuffle on, these are the current song and then the songs that follow in the play order.
 */
internal fun panelRows(queue: List<QueueRow>, ids: List<ULong>, currentId: ULong, shuffle: Boolean): List<QueueRow> {
    if (!shuffle) return queue
    val current = queue.firstOrNull { it.entryId == currentId } ?: return queue
    return listOf(current) + upNextRows(queue, ids, currentId, shuffle = true)
}
