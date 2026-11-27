// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline download quality and storage directory settings.

use std::path::Path;

use flutterplay_platform::Paths;

const ORIGINAL_KEY: &str = "original";
const KEY_SEPARATOR: char = '@';
const ALLOWED_BIT_RATES: &[i32] = &[64, 96, 128, 192, 256, 320];
const ALLOWED_FORMATS: &[&str] = &["mp3", "opus", "aac"];

/// Clean a filesystem path lexically, matching `QDir::cleanPath`.
pub(crate) fn clean_path(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let normalized = input.replace('\\', "/");
    let is_abs = normalized.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for segment in normalized.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if let Some(&last) = parts.last() {
                    if last != ".." {
                        parts.pop();
                    } else if !is_abs {
                        parts.push("..");
                    }
                } else if !is_abs {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    if is_abs {
        if parts.is_empty() {
            "/".to_owned()
        } else {
            format!("/{}", parts.join("/"))
        }
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

/// Quality of downloaded offline files: original or transcode.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct OfflineQuality {
    bit_rate_kbps: i32,
    format: String,
}

impl OfflineQuality {
    /// Return the original quality setting (no transcoding).
    pub fn original() -> Self {
        Self::default()
    }

    /// Return the allowed transcode bit rates in kbit/s.
    pub fn allowed_bit_rates() -> &'static [i32] {
        ALLOWED_BIT_RATES
    }

    /// Return the allowed transcode formats.
    pub fn allowed_formats() -> &'static [&'static str] {
        ALLOWED_FORMATS
    }

    /// Create a transcoded quality if both `bit_rate_kbps` and `format` are allowed.
    pub fn transcoded(bit_rate_kbps: i32, format: &str) -> Option<Self> {
        if !ALLOWED_BIT_RATES.contains(&bit_rate_kbps) || !ALLOWED_FORMATS.contains(&format) {
            return None;
        }
        Some(Self {
            bit_rate_kbps,
            format: format.to_owned(),
        })
    }

    /// Parse a stored quality key such as `"original"` or `"mp3@192"`.
    pub fn from_key(key: &str) -> Option<Self> {
        if key == ORIGINAL_KEY {
            return Some(Self::original());
        }
        let (format, rate_str) = key.split_once(KEY_SEPARATOR)?;
        let bit_rate = rate_str.parse::<i32>().ok()?;
        let quality = Self::transcoded(bit_rate, format)?;
        // Reject non-canonical keys such as "mp3@0192".
        (quality.key() == key).then_some(quality)
    }

    /// Return `true` when this quality selects the original file.
    pub fn is_original(&self) -> bool {
        self.bit_rate_kbps == 0
    }

    /// Return the bit rate in kbit/s, or `0` for the original file.
    pub fn bit_rate_kbps(&self) -> i32 {
        self.bit_rate_kbps
    }

    /// Return the format string, or empty for the original file.
    pub fn format(&self) -> &str {
        &self.format
    }

    /// Return the canonical storage key (`"original"` or `"<format>@<kbit/s>"`).
    pub fn key(&self) -> String {
        if self.is_original() {
            ORIGINAL_KEY.to_owned()
        } else {
            format!("{}{KEY_SEPARATOR}{}", self.format, self.bit_rate_kbps)
        }
    }
}

/// Validated settings of the offline cache.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfflineSettings {
    /// Root directory of offline files. Empty selects the default directory.
    pub storage_directory: String,
    pub quality: OfflineQuality,
    /// `false` until the user selects a storage directory.
    pub storage_chosen: bool,
}

impl OfflineSettings {
    /// Return the default offline storage folder inside `data_directory`.
    pub fn default_directory(data_directory: &str) -> String {
        clean_path(&format!("{data_directory}/offline"))
    }

    /// Return the default offline storage folder inside [`Paths::data_dir`].
    pub fn default_directory_from_paths(paths: &dyn Paths) -> String {
        Self::default_directory(&paths.data_dir())
    }

    /// Return `storage_directory` when non-empty, or [`Self::default_directory`].
    pub fn effective_directory(&self, data_directory: &str) -> String {
        if self.storage_directory.is_empty() {
            Self::default_directory(data_directory)
        } else {
            self.storage_directory.clone()
        }
    }

    /// Return `storage_directory` when non-empty, or the default inside [`Paths::data_dir`].
    pub fn effective_directory_from_paths(&self, paths: &dyn Paths) -> String {
        self.effective_directory(&paths.data_dir())
    }

    /// Clean a user-provided directory path. Return empty when empty or not absolute.
    pub fn clean_directory(path: &str) -> String {
        let trimmed = path.trim();
        if trimmed.is_empty() || !Path::new(trimmed).is_absolute() {
            return String::new();
        }
        clean_path(trimmed)
    }

    /// Build settings from stored values, resetting invalid directory or quality values to defaults.
    pub fn from_stored(storage_directory: &str, quality_key: &str, storage_chosen: bool) -> Self {
        Self {
            storage_directory: Self::clean_directory(storage_directory),
            quality: OfflineQuality::from_key(quality_key).unwrap_or_default(),
            storage_chosen,
        }
    }
}
