// SPDX-License-Identifier: GPL-3.0-or-later
//! The place of the icon file of the application.
//!
//! A desktop service that shows an icon (the notification daemon) looks up an icon name in its own icon theme.
//! It does not find the icon of an application that is not installed in the system, for example an AppImage.
//! The file URL of the icon file works for any service. The icon file lies in the data directories of the user
//! (`$XDG_DATA_HOME` and `$XDG_DATA_DIRS`). The AppImage puts its own directory in `$XDG_DATA_DIRS`.

use std::path::PathBuf;

use url::Url;

const SCALABLE_APPS: &str = "icons/hicolor/scalable/apps";

/// The data directories in the order of the search: `$XDG_DATA_HOME`, then `$XDG_DATA_DIRS`.
/// The values come from `lookup`, so a test does not read the process environment.
pub fn data_dirs(lookup: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let non_empty = |name: &str| lookup(name).filter(|value| !value.is_empty());
    let home = non_empty("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| non_empty("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let dirs =
        non_empty("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    home.into_iter()
        .chain(
            dirs.split(':')
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
        )
        .collect()
}

/// The reference of the icon for a service that cannot read our theme: the file URL of the scalable icon
/// `name` in the first data directory that has it, else the name itself.
pub fn icon_reference(name: &str, dirs: &[PathBuf]) -> String {
    dirs.iter()
        .map(|dir| dir.join(SCALABLE_APPS).join(format!("{name}.svg")))
        .find(|path| path.is_file())
        .and_then(|path| Url::from_file_path(path).ok())
        .map_or_else(|| name.to_owned(), String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_dirs_follow_the_environment() {
        let env = |name: &str| match name {
            "XDG_DATA_HOME" => Some("/h".to_owned()),
            "XDG_DATA_DIRS" => Some("/a::/b".to_owned()),
            _ => None,
        };
        assert_eq!(
            data_dirs(&env),
            [
                PathBuf::from("/h"),
                PathBuf::from("/a"),
                PathBuf::from("/b")
            ]
        );
        let defaults = |name: &str| (name == "HOME").then(|| "/home/x".to_owned());
        assert_eq!(
            data_dirs(&defaults),
            [
                PathBuf::from("/home/x/.local/share"),
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share")
            ]
        );
    }

    #[test]
    fn the_icon_file_gives_a_file_url_and_a_missing_file_gives_the_name() {
        let root = std::env::temp_dir().join(format!("flutterplay-icon-{}", std::process::id()));
        let dir = root.join(SCALABLE_APPS);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.id.svg"), "<svg/>").unwrap();
        let empty = root.join("empty");
        let dirs = [empty, root.clone()];
        let reference = icon_reference("app.id", &dirs);
        assert!(reference.starts_with("file:///"), "{reference}");
        assert!(reference.ends_with("/icons/hicolor/scalable/apps/app.id.svg"));
        assert_eq!(icon_reference("other.id", &dirs), "other.id");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
