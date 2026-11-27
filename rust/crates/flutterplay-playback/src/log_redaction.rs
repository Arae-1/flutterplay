// SPDX-License-Identifier: GPL-3.0-or-later
//! Query redaction for player log lines and error messages. The file matches `logredaction.*` of the C++ code.

use std::sync::LazyLock;

use regex::Regex;

/// Remove the query part of every HTTP and HTTPS address in `text`.
///
/// A stream address has the user name and the login token in its query.
/// Log text from the player can contain such an address.
pub fn redact_url_queries(text: &str) -> String {
    // The query ends at white space or a quote.
    static QUERY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(https?://[^\s"'?#]*)\?[^\s"']*"#)
            .expect("the URL query pattern is valid")
    });
    QUERY.replace_all(text, "${1}?<redacted>").into_owned()
}
