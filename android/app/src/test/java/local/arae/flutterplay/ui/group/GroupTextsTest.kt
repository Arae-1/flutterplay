// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.group

import org.junit.Assert.assertEquals
import org.junit.Test

class GroupTextsTest {
    @Test
    fun sanitizeGroupNameRemovesControlAndFormatCharactersAndCapsLength() {
        assertEquals("Anna's group", sanitizeGroupNameInput("Anna's\u0000\u200B group\n"))
        val longName = "a".repeat(300)
        assertEquals(250, sanitizeGroupNameInput(longName).length)
    }
}
