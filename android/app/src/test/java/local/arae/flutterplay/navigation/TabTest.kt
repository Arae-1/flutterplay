// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.navigation

import org.junit.Assert.assertEquals
import org.junit.Test

class TabTest {
    @Test
    fun ofStackReturnsHomeWhenStackIsEmpty() {
        assertEquals(Tab.Home, Tab.ofStack(emptyList()))
    }

    @Test
    fun ofStackReturnsHomeWhenNoDestinationIsATab() {
        assertEquals(Tab.Home, Tab.ofStack(listOf(Destination.AlbumDetail("a1"))))
    }

    @Test
    fun ofStackReturnsLastTabAboveDetailDestinations() {
        val stack = listOf(Destination.Home, Destination.Library, Destination.AlbumDetail("a1"))
        assertEquals(Tab.Library, Tab.ofStack(stack))
    }
}
