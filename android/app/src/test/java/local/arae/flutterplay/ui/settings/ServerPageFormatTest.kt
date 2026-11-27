// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class ServerPageFormatTest {
    @Test
    fun formatLastSync_parsesIsoUtcTimestamp() {
        val raw = "2026-11-20T10:00:00Z"
        val formatted = formatLastSync(raw)
        assertNotEquals(raw, formatted)
    }

    @Test
    fun formatLastSync_fallsBackOnInvalidInput() {
        val raw = "not-a-timestamp"
        assertEquals(raw, formatLastSync(raw))
    }
}
