// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi-provider metadata configuration types.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

/// A metadata provider that can supply artist biographies, portraits, links, similar artists, or album cover art.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetadataProvider {
    Subsonic,
    MusicBrainz,
    Wikipedia,
    ListenBrainz,
    CoverArtArchive,
    TheAudioDb,
}

impl MetadataProvider {
    /// All metadata providers in their default priority order.
    pub const ALL: [Self; 6] = [
        Self::Subsonic,
        Self::MusicBrainz,
        Self::Wikipedia,
        Self::ListenBrainz,
        Self::CoverArtArchive,
        Self::TheAudioDb,
    ];

    /// Stable lowercase identifier used in settings, attribution, and serialization.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Subsonic => "subsonic",
            Self::MusicBrainz => "musicbrainz",
            Self::Wikipedia => "wikipedia",
            Self::ListenBrainz => "listenbrainz",
            Self::CoverArtArchive => "coverartarchive",
            Self::TheAudioDb => "theaudiodb",
        }
    }

    /// Parse a provider from its stable identifier (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "subsonic" => Some(Self::Subsonic),
            "musicbrainz" => Some(Self::MusicBrainz),
            "wikipedia" => Some(Self::Wikipedia),
            "listenbrainz" => Some(Self::ListenBrainz),
            "coverartarchive" => Some(Self::CoverArtArchive),
            "theaudiodb" => Some(Self::TheAudioDb),
            _ => None,
        }
    }
}

impl fmt::Display for MetadataProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl FromStr for MetadataProvider {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

/// Configuration controlling which metadata providers are enabled and their priority order.
#[derive(Clone, PartialEq, Eq)]
pub struct MetadataConfig {
    /// Ordered list of providers, highest priority first.
    pub provider_order: Vec<MetadataProvider>,
    /// Set of enabled providers. Each provider is independently toggleable.
    pub enabled_providers: BTreeSet<MetadataProvider>,
    /// Optional custom API key for TheAudioDB. Never logged or printed in debug output.
    pub theaudiodb_api_key: String,
}

impl Default for MetadataConfig {
    fn default() -> Self {
        let enabled_providers = BTreeSet::from([
            MetadataProvider::Subsonic,
            MetadataProvider::MusicBrainz,
            MetadataProvider::Wikipedia,
            MetadataProvider::ListenBrainz,
            MetadataProvider::CoverArtArchive,
        ]);
        Self {
            provider_order: MetadataProvider::ALL.to_vec(),
            enabled_providers,
            theaudiodb_api_key: String::new(),
        }
    }
}

impl fmt::Debug for MetadataConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key_state = if self.theaudiodb_api_key.is_empty() {
            "<empty>"
        } else {
            "<redacted>"
        };
        f.debug_struct("MetadataConfig")
            .field("provider_order", &self.provider_order)
            .field("enabled_providers", &self.enabled_providers)
            .field("theaudiodb_api_key", &key_state)
            .finish()
    }
}

impl MetadataConfig {
    /// Return true when `provider` is enabled.
    pub fn is_enabled(&self, provider: MetadataProvider) -> bool {
        self.enabled_providers.contains(&provider)
    }

    /// Enable or disable `provider`.
    pub fn set_enabled(&mut self, provider: MetadataProvider, enabled: bool) {
        if enabled {
            self.enabled_providers.insert(provider);
        } else {
            self.enabled_providers.remove(&provider);
        }
    }

    /// Return the deduplicated provider priority order, appending any omitted providers in default order.
    pub fn normalized_order(&self) -> Vec<MetadataProvider> {
        let mut order = Vec::with_capacity(MetadataProvider::ALL.len());
        for provider in self
            .provider_order
            .iter()
            .copied()
            .chain(MetadataProvider::ALL)
        {
            if !order.contains(&provider) {
                order.push(provider);
            }
        }
        order
    }

    /// Return enabled providers in priority order (deduplicated).
    pub fn active_providers(&self) -> Vec<MetadataProvider> {
        self.normalized_order()
            .into_iter()
            .filter(|provider| self.is_enabled(*provider))
            .collect()
    }

    /// Return the priority index of `provider` among active providers, or `None` if disabled.
    pub fn active_priority(&self, provider: MetadataProvider) -> Option<usize> {
        self.active_providers().iter().position(|p| *p == provider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_id_parse_and_display_roundtrip() {
        for provider in MetadataProvider::ALL {
            let id = provider.id();
            assert_eq!(provider.to_string(), id);
            assert_eq!(MetadataProvider::parse(id), Some(provider));
            assert_eq!(id.parse::<MetadataProvider>(), Ok(provider));
            assert_eq!(
                MetadataProvider::parse(&format!("  {}  ", id.to_ascii_uppercase())),
                Some(provider)
            );
        }
        assert_eq!(MetadataProvider::parse("unknown"), None);
        assert_eq!("".parse::<MetadataProvider>(), Err(()));
    }

    #[test]
    fn default_config_enables_free_providers_and_disables_theaudiodb() {
        let config = MetadataConfig::default();
        assert_eq!(config.provider_order, MetadataProvider::ALL.to_vec());
        assert!(config.is_enabled(MetadataProvider::Subsonic));
        assert!(config.is_enabled(MetadataProvider::MusicBrainz));
        assert!(config.is_enabled(MetadataProvider::Wikipedia));
        assert!(config.is_enabled(MetadataProvider::ListenBrainz));
        assert!(config.is_enabled(MetadataProvider::CoverArtArchive));
        assert!(!config.is_enabled(MetadataProvider::TheAudioDb));
    }

    #[test]
    fn debug_output_never_leaks_theaudiodb_api_key() {
        let config = MetadataConfig {
            theaudiodb_api_key: "super-secret-tadb-key-999".to_owned(),
            ..MetadataConfig::default()
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains("super-secret-tadb-key-999"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    #[test]
    fn active_providers_respects_order_and_deduplicates() {
        let mut config = MetadataConfig {
            provider_order: vec![
                MetadataProvider::Wikipedia,
                MetadataProvider::MusicBrainz,
                MetadataProvider::Wikipedia,
                MetadataProvider::Subsonic,
            ],
            ..MetadataConfig::default()
        };
        config.set_enabled(MetadataProvider::ListenBrainz, false);
        assert_eq!(
            config.active_providers(),
            vec![
                MetadataProvider::Wikipedia,
                MetadataProvider::MusicBrainz,
                MetadataProvider::Subsonic,
                MetadataProvider::CoverArtArchive,
            ]
        );
    }
}
