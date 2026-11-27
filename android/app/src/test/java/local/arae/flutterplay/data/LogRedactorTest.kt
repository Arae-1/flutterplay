// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class LogRedactorTest {

    @Test
    fun redactsHttpAndHttpsQueryStrings() {
        val input = "GET https://music.example.com/rest/stream?u=alice&t=secret123&s=salt HTTP/1.1"
        val output = LogRedactor.redact(input)
        assertEquals("GET https://music.example.com/rest/stream?<redacted> HTTP/1.1", output)
    }

    @Test
    fun redactsMultipleUrlsInQuotes() {
        val input = """url="http://192.168.1.5:4533/rest/getCoverArt?id=al-1&p=enc:pw" next="https://a.b/x?k=v""""
        val output = LogRedactor.redact(input)
        assertFalse(output.contains("enc:pw"))
        assertFalse(output.contains("k=v"))
        assertEquals("""url="http://192.168.1.5:4533/rest/getCoverArt?<redacted>" next="https://a.b/x?<redacted>"""", output)
    }

    @Test
    fun redactsStandaloneAuthParamsAndBearerTokens() {
        val input = "Auth failed token=abc123 password=hunter2 Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig"
        val output = LogRedactor.redact(input)
        assertFalse(output.contains("abc123"))
        assertFalse(output.contains("hunter2"))
        assertFalse(output.contains("eyJhbGciOiJIUzI1NiJ9"))
        assertEquals("Auth failed token=<redacted> password=<redacted> Authorization: Bearer <redacted>", output)
    }

    @Test
    fun preservesNormalLogLinesWithoutSecrets() {
        val input = "I/PlaybackService: Track started: Midnight (192 kbps)"
        assertEquals(input, LogRedactor.redact(input))
    }
}
