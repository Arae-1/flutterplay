// SPDX-License-Identifier: GPL-3.0-or-later
//! XDG directories as `QStandardPaths` makes them on Linux.
//!
//! The application has no organization name, so Qt adds only the application name:
//! `AppDataLocation` is `$XDG_DATA_HOME/<app>`, `CacheLocation` is `$XDG_CACHE_HOME/<app>`, and
//! `ConfigLocation` is `$XDG_CONFIG_HOME`, the generic directory where `<app>rc` lives.
//! A variable that is unset or empty gives the default below `$HOME`, as in Qt.

use std::fmt;
use std::path::Path;

use flutterplay_platform::Paths;

/// Error from the lookup of the directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathsError {
    message: &'static str,
}

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for PathsError {}

/// The directories of one application, as strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XdgPaths {
    data: String,
    cache: String,
    config: String,
    app_config: String,
    download: String,
}

impl XdgPaths {
    /// Read the directories from the environment and from `user-dirs.dirs`.
    pub fn from_env(app_name: &str) -> Result<Self, PathsError> {
        let user_dirs = std::fs::read_to_string(
            Path::new(&Self::config_home_of(&|name| std::env::var(name).ok())?)
                .join("user-dirs.dirs"),
        )
        .ok();
        Self::from_lookup(
            app_name,
            &|name| std::env::var(name).ok(),
            user_dirs.as_deref(),
        )
    }

    /// Make the directories from a lookup of environment variables and the text of `user-dirs.dirs` (if there is one).
    /// The function has no access to the system.
    pub fn from_lookup(
        app_name: &str,
        env: &dyn Fn(&str) -> Option<String>,
        user_dirs: Option<&str>,
    ) -> Result<Self, PathsError> {
        let home = env("HOME")
            .filter(|value| !value.is_empty())
            .ok_or(PathsError {
                message: "the environment has no HOME",
            })?;
        let base = |variable: &str, fallback: &str| {
            env(variable)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| format!("{home}/{fallback}"))
        };
        let config = Self::config_home_of(env)?;
        let download = user_dirs
            .and_then(|text| user_dir(text, "XDG_DOWNLOAD_DIR", &home))
            .unwrap_or_else(|| format!("{home}/Downloads"));
        Ok(Self {
            data: format!("{}/{app_name}", base("XDG_DATA_HOME", ".local/share")),
            cache: format!("{}/{app_name}", base("XDG_CACHE_HOME", ".cache")),
            app_config: format!("{config}/{app_name}"),
            config,
            download,
        })
    }

    fn config_home_of(env: &dyn Fn(&str) -> Option<String>) -> Result<String, PathsError> {
        if let Some(value) = env("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            return Ok(value);
        }
        let home = env("HOME")
            .filter(|value| !value.is_empty())
            .ok_or(PathsError {
                message: "the environment has no HOME",
            })?;
        Ok(format!("{home}/.config"))
    }

    /// `QStandardPaths::AppConfigLocation`: the configuration directory of the application.
    pub fn app_config_dir(&self) -> &str {
        &self.app_config
    }
}

/// Find a directory in the text of `user-dirs.dirs`, as Qt does: the line is
/// `NAME="$HOME/path"` or `NAME="/absolute/path"`.
fn user_dir(text: &str, name: &str, home: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line
            .trim()
            .strip_prefix(name)?
            .trim_start()
            .strip_prefix('=')?;
        let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
        match value.strip_prefix("$HOME") {
            Some(rest) => Some(format!("{home}{rest}")),
            None if value.starts_with('/') => Some(value.to_owned()),
            None => None,
        }
    })
}

impl Paths for XdgPaths {
    fn data_dir(&self) -> String {
        self.data.clone()
    }

    fn cache_dir(&self) -> String {
        self.cache.clone()
    }

    fn config_dir(&self) -> String {
        self.config.clone()
    }

    fn download_dir(&self) -> String {
        self.download.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn defaults_below_home() {
        let paths = XdgPaths::from_lookup("app", &lookup(&[("HOME", "/home/u")]), None).unwrap();
        assert_eq!(paths.data_dir(), "/home/u/.local/share/app");
        assert_eq!(paths.cache_dir(), "/home/u/.cache/app");
        assert_eq!(paths.config_dir(), "/home/u/.config");
        assert_eq!(paths.app_config_dir(), "/home/u/.config/app");
        assert_eq!(paths.download_dir(), "/home/u/Downloads");
    }

    #[test]
    fn variables_override_and_empty_counts_as_unset() {
        let env = lookup(&[
            ("HOME", "/home/u"),
            ("XDG_DATA_HOME", "/d"),
            ("XDG_CACHE_HOME", ""),
            ("XDG_CONFIG_HOME", "/c"),
        ]);
        let paths = XdgPaths::from_lookup("app", &env, None).unwrap();
        assert_eq!(paths.data_dir(), "/d/app");
        assert_eq!(paths.cache_dir(), "/home/u/.cache/app");
        assert_eq!(paths.config_dir(), "/c");
        assert_eq!(paths.app_config_dir(), "/c/app");
    }

    #[test]
    fn missing_home_is_an_error() {
        assert!(XdgPaths::from_lookup("app", &lookup(&[]), None).is_err());
        assert!(XdgPaths::from_lookup("app", &lookup(&[("HOME", "")]), None).is_err());
    }

    #[test]
    fn download_dir_comes_from_user_dirs() {
        let env = lookup(&[("HOME", "/home/u")]);
        let text = "# comment\nXDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_DOWNLOAD_DIR=\"$HOME/Dl\"\n";
        let paths = XdgPaths::from_lookup("app", &env, Some(text)).unwrap();
        assert_eq!(paths.download_dir(), "/home/u/Dl");
        let absolute =
            XdgPaths::from_lookup("app", &env, Some("XDG_DOWNLOAD_DIR=\"/srv/dl\"\n")).unwrap();
        assert_eq!(absolute.download_dir(), "/srv/dl");
        let relative =
            XdgPaths::from_lookup("app", &env, Some("XDG_DOWNLOAD_DIR=\"dl\"\n")).unwrap();
        assert_eq!(relative.download_dir(), "/home/u/Downloads");
    }
}
