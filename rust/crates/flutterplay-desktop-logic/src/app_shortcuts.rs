// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules of the shortcuts of the windows: the 16 actions, their defaults, the conflicts, and the file.
//!
//! It is the Rust port of the logic of the C++ class `AppShortcuts` (`src/ui/glue/appshortcuts.cpp`). The class stores each
//! changed shortcut in the group "Shortcuts". The file drops a stored value that equals the default. A new value that
//! another action has clears that other action. Qt normalizes the key texts (`QKeySequence`). So the caller gives a
//! `normalize` function. The C++ shim keeps the labels, which are translated text.

/// One action of the shortcuts, with its default key sequence. The empty default means that the action has no shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: &'static str,
    pub default_sequence: &'static str,
    pub sequence: String,
}

impl Entry {
    /// True when the sequence is the default sequence.
    pub fn is_default(&self) -> bool {
        self.sequence == self.default_sequence
    }
}

/// The group of the file that holds the shortcuts.
pub const SHORTCUTS_GROUP: &str = "Shortcuts";

/// The actions in the order of the C++ class. The ids are the names of the QML properties.
const DEFAULTS: [(&str, &str); 16] = [
    ("back", "Alt+Left"),
    ("home", "Alt+Home"),
    ("settings", "Ctrl+,"),
    ("sidePanel", "F9"),
    ("refresh", "F5"),
    ("focusSearch", "Ctrl+F"),
    ("playPause", ""),
    ("next", ""),
    ("previous", ""),
    ("stop", ""),
    ("volumeUp", ""),
    ("volumeDown", ""),
    ("speedUp", ""),
    ("speedDown", ""),
    ("miniPlayer", ""),
    ("sleepTimer", ""),
];

/// The file of the shortcuts, as the logic sees it: one value for each id in the group "Shortcuts".
pub trait ShortcutStore {
    /// The stored text of an id, or `None` when the file has no key for it.
    fn read(&self, id: &str) -> Option<String>;
    /// Write the text of an id. The caller deletes an id that matches its default, not this function.
    fn write(&mut self, id: &str, sequence: &str);
    /// Remove the key of an id.
    fn delete(&mut self, id: &str);
    /// Save the file.
    fn sync(&mut self);
}

/// What a change did. The caller emits the signals and the row changes of the C++ class from it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Change {
    /// The rows whose sequence or default flag changed, in the order of the change.
    pub rows: Vec<usize>,
    /// The action that lost its sequence to a new conflicting one (`setShortcut` returns this).
    pub conflict_cleared: bool,
    /// True when a sequence changed. The function then saved the file.
    pub changed: bool,
}

/// The shortcuts of the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcuts {
    entries: Vec<Entry>,
}

impl Shortcuts {
    /// Read the shortcuts. The function normalizes a stored text. An id without a stored text takes its default.
    pub fn load(store: &dyn ShortcutStore, normalize: &dyn Fn(&str) -> String) -> Self {
        let entries = DEFAULTS
            .iter()
            .map(|(id, default)| Entry {
                id,
                default_sequence: default,
                sequence: match store.read(id) {
                    Some(text) => normalize(&text),
                    None => (*default).to_owned(),
                },
            })
            .collect();
        Self { entries }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The row of an id, or `None` for an id that is not an action.
    pub fn row_of(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    /// The active sequence of an id, or an empty text.
    pub fn sequence(&self, id: &str) -> String {
        self.row_of(id)
            .map(|row| self.entries[row].sequence.clone())
            .unwrap_or_default()
    }

    /// The default sequence of an id, or an empty text.
    pub fn default_sequence(&self, id: &str) -> String {
        self.row_of(id)
            .map(|row| self.entries[row].default_sequence.to_owned())
            .unwrap_or_default()
    }

    /// Set the shortcut of an id. `sequence` is the text that the user typed, normalized by `normalize`.
    /// Another action with the same sequence loses it. The file gets only the rows that changed.
    /// An id that is not an action changes nothing.
    pub fn set_shortcut(
        &mut self,
        store: &mut dyn ShortcutStore,
        normalize: &dyn Fn(&str) -> String,
        id: &str,
        sequence: &str,
    ) -> Change {
        let mut change = Change::default();
        let Some(target) = self.row_of(id) else {
            return change;
        };
        let normalized = normalize_text(normalize, sequence);
        if !normalized.is_empty() {
            for row in 0..self.entries.len() {
                if row == target || self.entries[row].sequence != normalized {
                    continue;
                }
                self.entries[row].sequence.clear();
                write_entry(store, &self.entries[row]);
                change.rows.push(row);
                change.conflict_cleared = true;
                change.changed = true;
            }
        }
        if self.entries[target].sequence != normalized {
            self.entries[target].sequence = normalized;
            write_entry(store, &self.entries[target]);
            change.rows.push(target);
            change.changed = true;
        }
        if change.changed {
            store.sync();
        }
        change
    }

    /// Set the shortcut of an id back to its default.
    pub fn reset_shortcut(
        &mut self,
        store: &mut dyn ShortcutStore,
        normalize: &dyn Fn(&str) -> String,
        id: &str,
    ) -> Change {
        match self.row_of(id) {
            Some(row) => {
                let default = self.entries[row].default_sequence.to_owned();
                self.set_shortcut(store, normalize, id, &default)
            }
            None => Change::default(),
        }
    }

    /// Set every shortcut back to its default. The file loses every key of the group. The function saves the file once.
    pub fn reset_all(&mut self, store: &mut dyn ShortcutStore) -> Change {
        let mut change = Change::default();
        for (row, entry) in self.entries.iter_mut().enumerate() {
            store.delete(entry.id);
            if entry.sequence != entry.default_sequence {
                entry.sequence = entry.default_sequence.to_owned();
                change.rows.push(row);
                change.changed = true;
            }
        }
        store.sync();
        change
    }
}

/// Write an entry to the file. A default is removed. Any other text is written.
fn write_entry(store: &mut dyn ShortcutStore, entry: &Entry) {
    if entry.is_default() {
        store.delete(entry.id);
    } else {
        store.write(entry.id, &entry.sequence);
    }
}

/// The text of a sequence after the trim of Qt. An empty text stays empty and is not normalized.
fn normalize_text(normalize: &dyn Fn(&str) -> String, sequence: &str) -> String {
    let trimmed = sequence.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        normalize(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// An in-memory file. It counts the saves.
    #[derive(Default)]
    struct MemoryStore {
        values: BTreeMap<String, String>,
        syncs: usize,
    }

    impl ShortcutStore for MemoryStore {
        fn read(&self, id: &str) -> Option<String> {
            self.values.get(id).cloned()
        }
        fn write(&mut self, id: &str, sequence: &str) {
            self.values.insert(id.to_owned(), sequence.to_owned());
        }
        fn delete(&mut self, id: &str) {
            self.values.remove(id);
        }
        fn sync(&mut self) {
            self.syncs += 1;
        }
    }

    /// The test normalizer. Qt writes `Ctrl+P` for `ctrl+p`; the tests use the text that Qt gives.
    fn normalize(text: &str) -> String {
        match text {
            "ctrl+p" => "Ctrl+P".to_owned(),
            other => other.to_owned(),
        }
    }

    #[test]
    fn the_defaults_are_the_sixteen_actions_of_the_specification() {
        let shortcuts = Shortcuts::load(&MemoryStore::default(), &normalize);
        assert_eq!(shortcuts.entries().len(), 16);
        assert_eq!(shortcuts.sequence("back"), "Alt+Left");
        assert_eq!(shortcuts.sequence("home"), "Alt+Home");
        assert_eq!(shortcuts.sequence("settings"), "Ctrl+,");
        assert_eq!(shortcuts.sequence("sidePanel"), "F9");
        assert_eq!(shortcuts.sequence("refresh"), "F5");
        assert_eq!(shortcuts.sequence("focusSearch"), "Ctrl+F");
        for id in [
            "playPause",
            "next",
            "previous",
            "stop",
            "volumeUp",
            "volumeDown",
            "speedUp",
            "speedDown",
            "miniPlayer",
            "sleepTimer",
        ] {
            assert_eq!(shortcuts.sequence(id), "");
            assert_eq!(shortcuts.default_sequence(id), "");
        }
        assert_eq!(shortcuts.entries()[0].id, "back");
        assert!(shortcuts.entries()[0].is_default());
    }

    #[test]
    fn an_unknown_id_gives_empty_answers() {
        let mut store = MemoryStore::default();
        let mut shortcuts = Shortcuts::load(&store, &normalize);
        assert_eq!(shortcuts.sequence("nope"), "");
        assert_eq!(shortcuts.default_sequence("nope"), "");
        assert_eq!(shortcuts.row_of("nope"), None);
        let change = shortcuts.set_shortcut(&mut store, &normalize, "nope", "F1");
        assert_eq!(change, Change::default());
        assert_eq!(store.syncs, 0);
    }

    #[test]
    fn a_stored_value_is_normalized_and_a_missing_one_takes_the_default() {
        let mut store = MemoryStore::default();
        store.write("playPause", "ctrl+p");
        let shortcuts = Shortcuts::load(&store, &normalize);
        assert_eq!(shortcuts.sequence("playPause"), "Ctrl+P");
        assert_eq!(shortcuts.sequence("back"), "Alt+Left");
    }

    #[test]
    fn set_clear_persist_and_conflict_handling() {
        let mut store = MemoryStore::default();
        let mut shortcuts = Shortcuts::load(&store, &normalize);

        // A custom shortcut without a conflict: no conflict is cleared, and the file is saved once.
        let change = shortcuts.set_shortcut(&mut store, &normalize, "playPause", "Ctrl+P");
        assert!(!change.conflict_cleared);
        assert!(change.changed);
        assert_eq!(change.rows, [6]);
        assert_eq!(shortcuts.sequence("playPause"), "Ctrl+P");
        assert_eq!(store.syncs, 1);

        // A sequence that another action uses: that action loses it, and the result is true.
        let change = shortcuts.set_shortcut(&mut store, &normalize, "next", "Ctrl+P");
        assert!(change.conflict_cleared);
        assert_eq!(shortcuts.sequence("next"), "Ctrl+P");
        assert_eq!(shortcuts.sequence("playPause"), "");

        // Clear a shortcut that has a default. The empty text is stored, so the value is not the default.
        let change = shortcuts.set_shortcut(&mut store, &normalize, "back", "");
        assert!(!change.conflict_cleared);
        assert_eq!(shortcuts.sequence("back"), "");
        assert!(!shortcuts.entries()[0].is_default());
        assert_eq!(store.read("back").as_deref(), Some(""));
    }

    #[test]
    fn a_change_that_does_nothing_does_not_save() {
        let mut store = MemoryStore::default();
        let mut shortcuts = Shortcuts::load(&store, &normalize);
        let change = shortcuts.set_shortcut(&mut store, &normalize, "back", "Alt+Left");
        assert_eq!(change, Change::default());
        assert_eq!(store.syncs, 0);
        assert!(store.values.is_empty());
    }

    #[test]
    fn a_value_that_equals_the_default_is_removed_from_the_file() {
        let mut store = MemoryStore::default();
        let mut shortcuts = Shortcuts::load(&store, &normalize);
        shortcuts.set_shortcut(&mut store, &normalize, "next", "Ctrl+N");
        assert_eq!(store.read("next").as_deref(), Some("Ctrl+N"));
        // The file drops a text that equals the default ("").
        shortcuts.set_shortcut(&mut store, &normalize, "next", "");
        assert_eq!(store.read("next"), None);
        shortcuts.reset_shortcut(&mut store, &normalize, "back");
        assert_eq!(store.read("back"), None);
    }

    #[test]
    fn persistence_across_restarts_and_resets() {
        let mut store = MemoryStore::default();
        {
            let mut shortcuts = Shortcuts::load(&store, &normalize);
            shortcuts.set_shortcut(&mut store, &normalize, "playPause", "Ctrl+P");
            shortcuts.set_shortcut(&mut store, &normalize, "next", "Ctrl+P");
            shortcuts.set_shortcut(&mut store, &normalize, "back", "");
        }
        let mut reloaded = Shortcuts::load(&store, &normalize);
        assert_eq!(reloaded.sequence("next"), "Ctrl+P");
        assert_eq!(reloaded.sequence("playPause"), "");
        assert_eq!(reloaded.sequence("back"), "");

        let change = reloaded.reset_shortcut(&mut store, &normalize, "back");
        assert_eq!(reloaded.sequence("back"), "Alt+Left");
        assert!(reloaded.entries()[0].is_default());
        assert!(change.changed);
        assert_eq!(reloaded.sequence("next"), "Ctrl+P");

        let change = reloaded.reset_all(&mut store);
        assert_eq!(reloaded.sequence("next"), "");
        assert_eq!(reloaded.sequence("back"), "Alt+Left");
        // Only "next" still differs: "back" was reset before, and "playPause" is already empty.
        assert_eq!(change.rows, [7]);
        assert!(store.values.is_empty());
    }

    #[test]
    fn reset_all_of_defaults_changes_nothing_but_saves_the_file() {
        let mut store = MemoryStore::default();
        let mut shortcuts = Shortcuts::load(&store, &normalize);
        let change = shortcuts.reset_all(&mut store);
        assert!(!change.changed);
        assert!(change.rows.is_empty());
        assert_eq!(store.syncs, 1);
    }
}
