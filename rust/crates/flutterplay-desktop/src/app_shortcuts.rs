//! `AppShortcuts`, the shortcuts of the windows as QML sees them. It is the Rust port of the C++ class `AppShortcuts`
//! (`src/ui/glue/appshortcuts.cpp`). It is a list model with one row for each action (16 rows).
//!
//! The rules are in `flutterplay_desktop_logic::app_shortcuts`. This file is the Qt side: the properties, the signals, the model
//! roles, and the calls of the shim (`src/ui/shim/shortcuts.h`, `src/ui/shim/shortcutfile.h`). The object reads and writes the
//! group "Shortcuts" of the settings file through the file that `makeAppShortcuts` attaches (`src/ui/shim/shortcutparts.cpp`).

use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};
use flutterplay_desktop_logic::app_shortcuts::{Change, ShortcutStore, Shortcuts};

/// The roles of the rows. They are `Qt::UserRole + 1` and the next four numbers, as in the C++ class.
const ID_ROLE: i32 = 257;
const LABEL_ROLE: i32 = 258;
const SEQUENCE_ROLE: i32 = 259;
const DEFAULT_SEQUENCE_ROLE: i32 = 260;
const IS_DEFAULT_ROLE: i32 = 261;

#[cxx_qt::bridge]
mod ffi {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The group "Shortcuts" of the settings file. See src/ui/shim/shortcutfile.h.
    unsafe extern "C++" {
        include!("ui/shim/shortcutfile.h");
        #[namespace = "Flutterplay"]
        type ShortcutFile;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/shortcutfile.h");

        #[rust_name = "has_entry"]
        fn shortcutHasEntry(file: &ShortcutFile, id: &QString) -> bool;
        #[rust_name = "read_entry"]
        fn shortcutValue(file: &ShortcutFile, id: &QString) -> QString;
        #[rust_name = "write_entry"]
        fn shortcutWriteEntry(file: &ShortcutFile, id: &QString, sequence: &QString);
        #[rust_name = "delete_entry"]
        fn shortcutDeleteEntry(file: &ShortcutFile, id: &QString);
        #[rust_name = "sync_file"]
        fn shortcutSync(file: &ShortcutFile);
    }

    // The Qt calls of src/ui/shim/shortcuts.h.
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/shortcuts.h");

        #[rust_name = "normalize_sequence"]
        fn normalizeSequence(text: &QString) -> QString;
        #[rust_name = "sequence_from_event"]
        fn keySequenceFromEvent(key: i32, modifiers: i32) -> QString;
        #[rust_name = "shortcut_label"]
        fn shortcutLabel(id: &QString) -> QString;
        #[rust_name = "shortcut_entry"]
        fn shortcutEntry(
            id: &QString,
            label: &QString,
            sequence: &QString,
            default_sequence: &QString,
            is_default: bool,
        ) -> QVariant;
    }

    // The attach function of src/ui/shim/shortcutparts.h makes the object with its file. The object has no constructor with a file.
    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(QList_QVariant, entries, READ = entries_list, NOTIFY = entries_changed)]
        #[qproperty(QString, back, READ = back_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, home, READ = home_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, settings, READ = settings_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, side_panel, READ = side_panel_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, refresh, READ = refresh_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, focus_search, READ = focus_search_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, play_pause, READ = play_pause_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, next, READ = next_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, previous, READ = previous_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, stop, READ = stop_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, volume_up, READ = volume_up_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, volume_down, READ = volume_down_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, speed_up, READ = speed_up_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, speed_down, READ = speed_down_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, mini_player, READ = mini_player_text, NOTIFY = shortcuts_changed)]
        #[qproperty(QString, sleep_timer, READ = sleep_timer_text, NOTIFY = shortcuts_changed)]
        type AppShortcuts = super::AppShortcutsRust;

        // The read functions of the properties.
        /// The list of the rows: one map for each action (see the property `entries`).
        fn entries_list(self: &AppShortcuts) -> QList_QVariant;
        fn back_text(self: &AppShortcuts) -> QString;
        fn home_text(self: &AppShortcuts) -> QString;
        fn settings_text(self: &AppShortcuts) -> QString;
        fn side_panel_text(self: &AppShortcuts) -> QString;
        fn refresh_text(self: &AppShortcuts) -> QString;
        fn focus_search_text(self: &AppShortcuts) -> QString;
        fn play_pause_text(self: &AppShortcuts) -> QString;
        fn next_text(self: &AppShortcuts) -> QString;
        fn previous_text(self: &AppShortcuts) -> QString;
        fn stop_text(self: &AppShortcuts) -> QString;
        fn volume_up_text(self: &AppShortcuts) -> QString;
        fn volume_down_text(self: &AppShortcuts) -> QString;
        fn speed_up_text(self: &AppShortcuts) -> QString;
        fn speed_down_text(self: &AppShortcuts) -> QString;
        fn mini_player_text(self: &AppShortcuts) -> QString;
        fn sleep_timer_text(self: &AppShortcuts) -> QString;

        /// The file of the settings. The factory calls this once, before the object is used.
        unsafe fn attach(self: Pin<&mut AppShortcuts>, file: *mut ShortcutFile);

        /// The active sequence of an id, or an empty text for an id that is not an action.
        #[qinvokable]
        fn sequence(self: &AppShortcuts, id: &QString) -> QString;
        /// The default sequence of an id, or an empty text.
        #[qinvokable]
        fn default_sequence(self: &AppShortcuts, id: &QString) -> QString;
        /// Set the shortcut of an id. Returns true when another action lost the same sequence.
        #[qinvokable]
        fn set_shortcut(self: Pin<&mut AppShortcuts>, id: &QString, sequence: &QString) -> bool;
        /// Set the shortcut of an id back to its default.
        #[qinvokable]
        fn reset_shortcut(self: Pin<&mut AppShortcuts>, id: &QString);
        /// Set every shortcut back to its default.
        #[qinvokable]
        fn reset_all(self: Pin<&mut AppShortcuts>);
        /// The portable key sequence of a key press. Empty for a bare modifier key.
        #[qinvokable]
        fn key_sequence_from_event(self: &AppShortcuts, key: i32, modifiers: i32) -> QString;

        #[qsignal]
        fn shortcuts_changed(self: Pin<&mut AppShortcuts>);
        #[qsignal]
        fn entries_changed(self: Pin<&mut AppShortcuts>);

        #[cxx_override]
        fn data(self: &AppShortcuts, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &AppShortcuts, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &AppShortcuts) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn index(self: &AppShortcuts, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut AppShortcuts>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for AppShortcuts {}
}

pub use ffi::AppShortcuts;
use ffi::{
    ShortcutFile, delete_entry, has_entry, normalize_sequence, read_entry, sequence_from_event,
    shortcut_entry, shortcut_label, sync_file, write_entry,
};

/// The state of the object.
#[derive(Default)]
pub struct AppShortcutsRust {
    /// The rules and the rows. None until the file is attached.
    shortcuts: Option<Shortcuts>,
    /// The settings file of the object. Null until it is attached. The factory owns the file.
    file: Option<*mut ShortcutFile>,
}

/// The file as the rules see it.
struct FileStore<'a>(&'a ShortcutFile);

impl ShortcutStore for FileStore<'_> {
    fn read(&self, id: &str) -> Option<String> {
        let key = QString::from(id);
        has_entry(self.0, &key).then(|| read_entry(self.0, &key).to_string())
    }

    fn write(&mut self, id: &str, sequence: &str) {
        write_entry(self.0, &QString::from(id), &QString::from(sequence));
    }

    fn delete(&mut self, id: &str) {
        delete_entry(self.0, &QString::from(id));
    }

    fn sync(&mut self) {
        sync_file(self.0);
    }
}

/// The Qt key sequence of a text, as the rules need it.
fn normalize(text: &str) -> String {
    normalize_sequence(&QString::from(text)).to_string()
}

impl AppShortcutsRust {
    fn sequence_of(&self, id: &str) -> QString {
        QString::from(
            self.shortcuts
                .as_ref()
                .map(|shortcuts| shortcuts.sequence(id))
                .unwrap_or_default()
                .as_str(),
        )
    }
}

impl AppShortcuts {
    fn entries_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        let Some(shortcuts) = self.rust().shortcuts.as_ref() else {
            return list;
        };
        for entry in shortcuts.entries() {
            list.append(shortcut_entry(
                &QString::from(entry.id),
                &shortcut_label(&QString::from(entry.id)),
                &QString::from(entry.sequence.as_str()),
                &QString::from(entry.default_sequence),
                entry.is_default(),
            ));
        }
        list
    }

    fn back_text(&self) -> QString {
        self.rust().sequence_of("back")
    }
    fn home_text(&self) -> QString {
        self.rust().sequence_of("home")
    }
    fn settings_text(&self) -> QString {
        self.rust().sequence_of("settings")
    }
    fn side_panel_text(&self) -> QString {
        self.rust().sequence_of("sidePanel")
    }
    fn refresh_text(&self) -> QString {
        self.rust().sequence_of("refresh")
    }
    fn focus_search_text(&self) -> QString {
        self.rust().sequence_of("focusSearch")
    }
    fn play_pause_text(&self) -> QString {
        self.rust().sequence_of("playPause")
    }
    fn next_text(&self) -> QString {
        self.rust().sequence_of("next")
    }
    fn previous_text(&self) -> QString {
        self.rust().sequence_of("previous")
    }
    fn stop_text(&self) -> QString {
        self.rust().sequence_of("stop")
    }
    fn volume_up_text(&self) -> QString {
        self.rust().sequence_of("volumeUp")
    }
    fn volume_down_text(&self) -> QString {
        self.rust().sequence_of("volumeDown")
    }
    fn speed_up_text(&self) -> QString {
        self.rust().sequence_of("speedUp")
    }
    fn speed_down_text(&self) -> QString {
        self.rust().sequence_of("speedDown")
    }
    fn mini_player_text(&self) -> QString {
        self.rust().sequence_of("miniPlayer")
    }
    fn sleep_timer_text(&self) -> QString {
        self.rust().sequence_of("sleepTimer")
    }

    /// The file attaches once. The rows load from it.
    unsafe fn attach(mut self: Pin<&mut Self>, file: *mut ShortcutFile) {
        // SAFETY: the factory gives a file that lives as long as the object.
        let store = FileStore(unsafe { &*file });
        let loaded = Shortcuts::load(&store, &normalize);
        let state = self.as_mut().rust_mut().get_mut();
        state.file = Some(file);
        state.shortcuts = Some(loaded);
    }

    fn sequence(&self, id: &QString) -> QString {
        self.rust().sequence_of(&id.to_string())
    }

    fn default_sequence(&self, id: &QString) -> QString {
        let text = self
            .rust()
            .shortcuts
            .as_ref()
            .map(|shortcuts| shortcuts.default_sequence(&id.to_string()))
            .unwrap_or_default();
        QString::from(text.as_str())
    }

    fn set_shortcut(mut self: Pin<&mut Self>, id: &QString, sequence: &QString) -> bool {
        let Some(change) = self.as_mut().change_with(|shortcuts, store| {
            shortcuts.set_shortcut(store, &normalize, &id.to_string(), &sequence.to_string())
        }) else {
            return false;
        };
        let conflict = change.conflict_cleared;
        self.emit_change(&change);
        conflict
    }

    fn reset_shortcut(mut self: Pin<&mut Self>, id: &QString) {
        if let Some(change) = self.as_mut().change_with(|shortcuts, store| {
            shortcuts.reset_shortcut(store, &normalize, &id.to_string())
        }) {
            self.emit_change(&change);
        }
    }

    fn reset_all(mut self: Pin<&mut Self>) {
        if let Some(change) = self
            .as_mut()
            .change_with(|shortcuts, store| shortcuts.reset_all(store))
        {
            self.emit_change(&change);
        }
    }

    fn key_sequence_from_event(&self, key: i32, modifiers: i32) -> QString {
        sequence_from_event(key, modifiers)
    }

    /// Run a change of the rules on the file. None when no file is attached.
    fn change_with(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut Shortcuts, &mut FileStore<'_>) -> Change,
    ) -> Option<Change> {
        let state = self.as_mut().rust_mut().get_mut();
        let file = state.file?;
        let shortcuts = state.shortcuts.as_mut()?;
        // SAFETY: the factory gives a file that lives as long as the object.
        let mut store = FileStore(unsafe { &*file });
        Some(change(shortcuts, &mut store))
    }

    /// Tell the views the rows that changed, then the properties when a sequence changed.
    fn emit_change(mut self: Pin<&mut Self>, change: &Change) {
        let roles = {
            let mut roles = QList::<i32>::default();
            roles.append(SEQUENCE_ROLE);
            roles.append(IS_DEFAULT_ROLE);
            roles
        };
        for row in &change.rows {
            let index = self.index(*row as i32, 0, &QModelIndex::default());
            self.as_mut().data_changed(&index, &index, &roles);
        }
        if change.changed {
            self.as_mut().shortcuts_changed();
            self.as_mut().entries_changed();
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        if !index.is_valid() || index.parent().is_valid() {
            return QVariant::default();
        }
        let Some(entry) = self
            .rust()
            .shortcuts
            .as_ref()
            .and_then(|shortcuts| shortcuts.entries().get(index.row() as usize))
        else {
            return QVariant::default();
        };
        match role {
            ID_ROLE => QVariant::from(&QString::from(entry.id)),
            LABEL_ROLE => QVariant::from(&shortcut_label(&QString::from(entry.id))),
            SEQUENCE_ROLE => QVariant::from(&QString::from(entry.sequence.as_str())),
            DEFAULT_SEQUENCE_ROLE => QVariant::from(&QString::from(entry.default_sequence)),
            IS_DEFAULT_ROLE => QVariant::from(&entry.is_default()),
            _ => QVariant::default(),
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            return 0;
        }
        self.rust()
            .shortcuts
            .as_ref()
            .map_or(0, |shortcuts| shortcuts.entries().len() as i32)
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        names.insert(ID_ROLE, QByteArray::from("id"));
        names.insert(LABEL_ROLE, QByteArray::from("label"));
        names.insert(SEQUENCE_ROLE, QByteArray::from("sequence"));
        names.insert(DEFAULT_SEQUENCE_ROLE, QByteArray::from("defaultSequence"));
        names.insert(IS_DEFAULT_ROLE, QByteArray::from("isDefault"));
        names
    }
}
