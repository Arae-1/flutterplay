// SPDX-License-Identifier: GPL-3.0-or-later
//! Connection settings of one Navidrome server.
//! The password is not part of this type. A `SecretStore` keeps it.
//!
//! The address is text, as the user typed it. The profile store keeps the same text.
//! The scheme and the host come from the text when a function needs them.
//! A text that is not an address is still a legal value. Examples are "not an address" and "https://".
//! Then the profile is not valid. The display name shows the text.

use url::Url;

/// The scheme (in lower case) and the host (in lower case, no brackets) of an address text.
/// Both are empty when the text has none.
pub fn address_parts(text: &str) -> (String, String) {
    if let Ok(url) = Url::parse(text) {
        let host = url
            .host_str()
            .unwrap_or("")
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned();
        return (url.scheme().to_owned(), host);
    }
    // The text does not parse (for example "https://" has no host). Read the scheme from the text.
    let scheme = text
        .split_once("://")
        .map(|(scheme, _)| scheme)
        .filter(|scheme| {
            scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    (scheme, String::new())
}

/// True when two address texts name the same address. The scheme and the host are compared without case.
/// A path "/" and no path are different, as for `QUrl`.
fn same_address(a: &str, b: &str) -> bool {
    fn normal(text: &str) -> String {
        match text.split_once("://") {
            Some((scheme, rest)) => {
                let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                format!(
                    "{}://{}{}",
                    scheme.to_ascii_lowercase(),
                    rest[..authority_end].to_ascii_lowercase(),
                    &rest[authority_end..]
                )
            }
            None => text.to_owned(),
        }
    }
    normal(a) == normal(b)
}

/// Connection settings of one Navidrome server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerProfile {
    /// The address of the server, for example "https://music.example.org/navidrome".
    pub base_url: String,
    pub user_name: String,
    /// Identifier of the stored profile. It names the data directory and the credential entry.
    /// Empty until the profile store saves the profile.
    pub id: String,
    /// The address for which the user confirmed a connection without encryption. Empty when there is no confirmation.
    /// A confirmation counts only for this exact address. A profile with another address needs a new confirmation.
    pub plain_http_confirmed_url: String,
    /// The name that the user gave to the server. Empty when the user gave none.
    pub name: String,
}

impl ServerProfile {
    pub fn new(base_url: impl Into<String>, user_name: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            user_name: user_name.into(),
            ..Self::default()
        }
    }

    /// The name for the user interface: the name of the user, else the host of the address, else the address.
    pub fn display_name(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let (_, host) = address_parts(&self.base_url);
        if host.is_empty() {
            self.base_url.clone()
        } else {
            host
        }
    }

    /// True when the address uses a scheme and a host that the clients can use.
    pub fn is_valid(&self) -> bool {
        let (scheme, host) = address_parts(&self.base_url);
        (scheme == "http" || scheme == "https") && !host.is_empty() && !self.user_name.is_empty()
    }

    /// True when the address uses http. The user interface shows a warning for these profiles.
    pub fn uses_plain_http(&self) -> bool {
        address_parts(&self.base_url).0 == "http"
    }

    /// True when the address uses http and the user has not confirmed this address.
    pub fn needs_plain_http_confirmation(&self) -> bool {
        self.uses_plain_http() && !same_address(&self.plain_http_confirmed_url, &self.base_url)
    }

    /// Record that the user confirmed the connection without encryption to the current address.
    pub fn confirm_plain_http(&mut self) {
        self.plain_http_confirmed_url = self.base_url.clone();
    }
}
