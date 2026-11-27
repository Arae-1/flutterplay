//! Reader and writer of the INI file format of KConfig.
//!
//! The crate has no Qt type and no fixed path. The caller gives the path of the file.
//! A file that the crate reads and writes without a change keeps every byte: comments,
//! order, blank lines, unknown keys, and the escapes.
//! After a change the crate writes the file the way KConfig does: no comment and no blank line
//! inside a group, one blank line before each group, and no group without keys. KConfig keeps the
//! file as it is when nothing changes, and the crate does the same.
//! The escapes and the number format are the ones of KConfig 6.32 (the cross test `tst_settingsgolden`).
//!
//! Group names are slices of names: `["Equalizer", "Preset0"]` is the group `[Equalizer][Preset0]`.
//! The empty slice is the top level, before the first header.
//!
//! Known differences from KConfig, on purpose: the crate does not read the flags
//! `[$i]`, `[$e]` and `[$d]` of a key, and it does not read the keys with a locale `[de]`.
//! It keeps these lines as they are.

mod encoding;
mod file;

pub use file::SettingsFile;
