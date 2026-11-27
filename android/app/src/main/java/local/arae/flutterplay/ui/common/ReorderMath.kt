// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import kotlin.math.roundToInt

/** The number of rows that a drag of [dragPx] moves a row that is [rowPx] high. A drag up gives a negative number. */
fun rowsMoved(dragPx: Float, rowPx: Float): Int = if (rowPx > 0f) (dragPx / rowPx).roundToInt() else 0

/** The row where the row [from] ends when it moves by [rows] rows. The row stays inside a list of [count] rows. */
fun targetRow(from: Int, rows: Int, count: Int): Int = (from + rows).coerceIn(0, (count - 1).coerceAtLeast(0))

/** The list after the item at [from] moved so that it ends at [to]. The other items keep their order. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> {
    if (from !in indices || to !in indices || from == to) return this
    return toMutableList().also { it.add(to, it.removeAt(from)) }
}
