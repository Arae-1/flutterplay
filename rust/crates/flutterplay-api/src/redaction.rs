// SPDX-License-Identifier: GPL-3.0-or-later
//! Remove secrets from addresses and from texts that can hold an address (the error text of the network layer, a log line).
//! A Subsonic request address holds the user name, the login token, and the salt in its query.

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::query::decode_component;

/// The text that replaces a secret value.
pub const REDACTED: &str = "***";

/// The query keys with a secret value, in the order that `redact_url` writes them.
const SECRET_KEYS: [&str; 7] = ["u", "t", "s", "p", "apiKey", "c", "v"];

/// Return the address with the values of the query keys u, t, s, p, apiKey, c, and v replaced by "***".
/// The key names stay. The secret items go to the end of the query, in the order of the key list above.
/// A password in the user information of the address is replaced too.
pub fn redact_url(url: &Url) -> Url {
    let mut result = url.clone();
    if result
        .password()
        .is_some_and(|password| !password.is_empty())
    {
        // Setting a password cannot fail for an address that has a host and had a password.
        let _ = result.set_password(Some(REDACTED));
    }
    let Some(query) = url.query() else {
        return result;
    };
    let mut kept: Vec<&str> = Vec::new();
    let mut secret_counts = [0usize; SECRET_KEYS.len()];
    for item in query.split('&').filter(|item| !item.is_empty()) {
        let key = decode_component(item.split_once('=').map_or(item, |(key, _)| key));
        match SECRET_KEYS.iter().position(|secret| *secret == key) {
            Some(position) => secret_counts[position] += 1,
            None => kept.push(item),
        }
    }
    if secret_counts.iter().all(|count| *count == 0) {
        return result;
    }
    let mut text = kept.join("&");
    for (key, count) in SECRET_KEYS.iter().zip(secret_counts) {
        for _ in 0..count {
            if !text.is_empty() {
                text.push('&');
            }
            text.push_str(key);
            text.push('=');
            text.push_str(REDACTED);
        }
    }
    result.set_query(Some(&text));
    result
}

/// Return the text with the secret query values of every http and https address replaced by "***".
/// Use it for each text that can hold an address, for example the error text of the network layer or a log line.
pub fn redact_text(text: &str) -> String {
    // A value ends at "&", at "#", at white space, or at a quote.
    static VALUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)([?&](?:u|t|s|p|apiKey|c|v))=[^&#\x20\t\n\x0B\x0C\r"']*"#)
            .expect("the pattern of the secret values is valid")
    });
    // A password in the user information of an address: "scheme://user:password@host".
    static USER_INFO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(https?://[^/:@\x20\t\n\x0B\x0C\r"']*):[^/@\x20\t\n\x0B\x0C\r"']*@"#)
            .expect("the pattern of the user information is valid")
    });
    let text = VALUE.replace_all(text, "${1}=***");
    USER_INFO.replace_all(&text, "${1}:***@").into_owned()
}
