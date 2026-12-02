// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

/**
 * Redacts credentials, tokens, and URL query strings from diagnostic log text.
 * Matches the query redaction rule in `rust/crates/flutterplay-playback/src/log_redaction.rs`.
 */
object LogRedactor {
    private val URL_QUERY_REGEX = Regex("""(?i)(https?://[^\s"'?#]*)\?[^\s"']*""")
    private val AUTH_PARAM_REGEX = Regex("""(?i)\b(p|t|s|password|token|salt|authorization|apiKey|api_key)=([^\s&"']+)""")
    private val AUTH_SCHEME_REGEX = Regex("""(?i)\b(Bearer|Basic)\s+[A-Za-z0-9\-._~+/]+=*""")

    /** Returns [text] with HTTP/HTTPS query strings, auth parameters, and Bearer/Basic credentials redacted. */
    fun redact(text: String): String {
        var out = URL_QUERY_REGEX.replace(text) { "${it.groupValues[1]}?<redacted>" }
        out = AUTH_PARAM_REGEX.replace(out) { "${it.groupValues[1]}=<redacted>" }
        out = AUTH_SCHEME_REGEX.replace(out) { "${it.groupValues[1]} <redacted>" }
        return out
    }
}
