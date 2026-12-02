use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::encoding::{
    decode_list, encode_list, escape_group, escape_key, escape_value, format_double, parse_bool,
    trim_kconfig, unescape,
};

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    /// The decoded key.
    key: String,
    /// The value as the file has it (with escapes), without the space around it.
    value: String,
    /// The full text of the line, as the file has it.
    line: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Line {
    /// A comment, a blank line, or a line that the crate does not understand.
    Raw(String),
    Entry(Entry),
}

#[derive(Debug, Clone, PartialEq)]
struct Section {
    path: Vec<String>,
    /// The text of the header line. `None` for the top level before the first header.
    header: Option<String>,
    lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq)]
enum Mutation {
    SetEncoded {
        group: Vec<String>,
        key: String,
        value: String,
    },
    DeleteKey {
        group: Vec<String>,
        key: String,
    },
    DeleteGroup {
        group: Vec<String>,
    },
}

/// The content of one KConfig file.
#[derive(Debug, Clone)]
pub struct SettingsFile {
    sections: Vec<Section>,
    final_newline: bool,
    /// True after a change. KConfig writes the whole file again after a change, so the text then has no comments.
    changed: bool,
    pending_mutations: Vec<Mutation>,
}

impl PartialEq for SettingsFile {
    fn eq(&self, other: &Self) -> bool {
        self.sections == other.sections
            && self.final_newline == other.final_newline
            && self.changed == other.changed
    }
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self::new()
    }
}

/// Split a header line into the group path. `None` if the line is not a header.
fn parse_header(line: &str) -> Option<Vec<String>> {
    let mut rest = trim_kconfig(line);
    let mut path = Vec::new();
    while !rest.is_empty() {
        let inner = rest.strip_prefix('[')?;
        let end = inner.find(']')?;
        path.push(unescape(&inner[..end]));
        rest = &inner[end + 1..];
    }
    if path.is_empty() {
        return None;
    }
    // A trailing flag such as `[$i]` is not a part of the group name.
    while path.len() > 1 && path.last().is_some_and(|name| name.starts_with('$')) {
        path.pop();
    }
    Some(path)
}

fn parse_entry(line: &str) -> Option<Entry> {
    let (key, value) = trim_kconfig(line).split_once('=')?;
    let key = trim_kconfig(key);
    if key.is_empty() {
        return None;
    }
    Some(Entry {
        key: unescape(key),
        value: trim_kconfig(value).to_owned(),
        line: line.to_owned(),
    })
}

fn header_text(path: &[String]) -> String {
    path.iter()
        .map(|name| format!("[{}]", escape_group(name)))
        .collect()
}

fn same_path(section: &[String], wanted: &[&str]) -> bool {
    section.len() == wanted.len()
        && section
            .iter()
            .zip(wanted)
            .all(|(left, right)| left == right)
}

fn starts_with_path(section: &[String], prefix: &[&str]) -> bool {
    section.len() >= prefix.len()
        && section
            .iter()
            .zip(prefix)
            .all(|(left, right)| left == right)
}

impl SettingsFile {
    /// An empty file.
    pub fn new() -> Self {
        Self {
            sections: Vec::new(),
            final_newline: true,
            changed: false,
            pending_mutations: Vec::new(),
        }
    }

    /// Parse the text of a file.
    pub fn parse(text: &str) -> Self {
        let mut sections = vec![Section {
            path: Vec::new(),
            header: None,
            lines: Vec::new(),
        }];
        let final_newline = text.is_empty() || text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        if !text.is_empty() {
            for line in body.split('\n') {
                let trimmed = trim_kconfig(line);
                let current = sections.last_mut().expect("the list has a first section");
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    current.lines.push(Line::Raw(line.to_owned()));
                } else if trimmed.starts_with('[') {
                    if let Some(path) = parse_header(trimmed) {
                        sections.push(Section {
                            path,
                            header: Some(line.to_owned()),
                            lines: Vec::new(),
                        });
                    } else {
                        current.lines.push(Line::Raw(line.to_owned()));
                    }
                } else if let Some(entry) = parse_entry(line) {
                    current.lines.push(Line::Entry(entry));
                } else {
                    current.lines.push(Line::Raw(line.to_owned()));
                }
            }
        }
        Self {
            sections,
            final_newline,
            changed: false,
            pending_mutations: Vec::new(),
        }
    }

    /// Read a file. A file that does not exist gives an empty content.
    pub fn read(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::new()),
            Err(error) => Err(error),
        }
    }

    /// Write the file. The function writes a temporary file next to the target and then renames it.
    /// A new file gets the mode 0600, like KConfig.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty());
        if let Some(directory) = directory {
            fs::create_dir_all(directory)?;
        }
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let temporary = path.with_file_name(format!(
            ".{}.tmp{}",
            name.to_string_lossy(),
            std::process::id()
        ));
        let result = (|| {
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temporary)?;
            file.write_all(self.to_text().as_bytes())?;
            file.sync_all()?;
            #[cfg(unix)]
            if let Ok(existing) = fs::metadata(path) {
                fs::set_permissions(&temporary, existing.permissions())?;
            }
            fs::rename(&temporary, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    /// Merge pending mutations onto the current file on disk and write it atomically, preserving any external sections.
    pub fn sync_to(&mut self, path: &Path) -> io::Result<()> {
        if self.pending_mutations.is_empty() && path.exists() {
            return Ok(());
        }
        let mut disk = Self::read(path)?;
        for mutation in &self.pending_mutations {
            match mutation {
                Mutation::SetEncoded { group, key, value } => {
                    let group_refs: Vec<&str> = group.iter().map(String::as_str).collect();
                    disk.set_encoded(&group_refs, key, value.clone());
                }
                Mutation::DeleteKey { group, key } => {
                    let group_refs: Vec<&str> = group.iter().map(String::as_str).collect();
                    disk.delete_key(&group_refs, key);
                }
                Mutation::DeleteGroup { group } => {
                    let group_refs: Vec<&str> = group.iter().map(String::as_str).collect();
                    disk.delete_group(&group_refs);
                }
            }
        }
        disk.write(path)?;
        self.sections = disk.sections;
        self.final_newline = disk.final_newline;
        self.changed = disk.changed;
        self.pending_mutations.clear();
        Ok(())
    }

    /// The text of the file. A file without a change keeps its text. A changed file has the form that KConfig writes:
    /// the top-level keys, then each group with keys, after one blank line. Comments and blank lines are gone.
    pub fn to_text(&self) -> String {
        if self.changed {
            return self.kconfig_text();
        }
        let mut lines: Vec<&str> = Vec::new();
        for section in &self.sections {
            if let Some(header) = &section.header {
                lines.push(header);
            }
            for line in &section.lines {
                lines.push(match line {
                    Line::Raw(text) => text,
                    Line::Entry(entry) => &entry.line,
                });
            }
        }
        let mut text = lines.join("\n");
        if !lines.is_empty() && self.final_newline {
            text.push('\n');
        }
        text
    }

    fn kconfig_text(&self) -> String {
        let mut lines: Vec<&str> = Vec::new();
        for section in &self.sections {
            let entries: Vec<&str> = section
                .lines
                .iter()
                .filter_map(|line| match line {
                    Line::Entry(entry) => Some(entry.line.as_str()),
                    Line::Raw(_) => None,
                })
                .collect();
            // KConfig writes no group without keys.
            if entries.is_empty() {
                continue;
            }
            if let Some(header) = &section.header {
                if !lines.is_empty() {
                    lines.push("");
                }
                lines.push(header);
            }
            lines.extend(entries);
        }
        let mut text = lines.join("\n");
        if !lines.is_empty() {
            text.push('\n');
        }
        text
    }

    fn find_entry(&self, group: &[&str], key: &str) -> Option<&Entry> {
        self.sections
            .iter()
            .rev()
            .filter(|section| same_path(&section.path, group))
            .flat_map(|section| section.lines.iter().rev())
            .find_map(|line| match line {
                Line::Entry(entry) if entry.key == key => Some(entry),
                _ => None,
            })
    }

    /// True if the group has the key.
    pub fn has_key(&self, group: &[&str], key: &str) -> bool {
        self.find_entry(group, key).is_some()
    }

    /// True if the file has a header for the group.
    pub fn has_group(&self, group: &[&str]) -> bool {
        self.sections
            .iter()
            .any(|section| section.header.is_some() && same_path(&section.path, group))
    }

    /// The names of the direct child groups, in the order of the file.
    pub fn group_names(&self, parent: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for section in &self.sections {
            if section.header.is_some()
                && section.path.len() > parent.len()
                && starts_with_path(&section.path, parent)
            {
                let name = &section.path[parent.len()];
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names
    }

    /// The decoded text of a key.
    pub fn get_string(&self, group: &[&str], key: &str) -> Option<String> {
        self.find_entry(group, key)
            .map(|entry| unescape(&entry.value))
    }

    /// A key that is not in the file, or has a text that is not a number, gives `None`.
    pub fn get_bool(&self, group: &[&str], key: &str) -> Option<bool> {
        parse_bool(&self.get_string(group, key)?)
    }

    pub fn get_i32(&self, group: &[&str], key: &str) -> Option<i32> {
        self.get_string(group, key)?.trim().parse().ok()
    }

    pub fn get_f64(&self, group: &[&str], key: &str) -> Option<f64> {
        self.get_string(group, key)?.trim().parse().ok()
    }

    pub fn get_string_list(&self, group: &[&str], key: &str) -> Option<Vec<String>> {
        self.get_string(group, key).map(|text| decode_list(&text))
    }

    pub fn set_string(&mut self, group: &[&str], key: &str, value: &str) {
        self.set_encoded(group, key, escape_value(value));
    }

    pub fn set_bool(&mut self, group: &[&str], key: &str, value: bool) {
        self.set_encoded(group, key, if value { "true" } else { "false" }.to_owned());
    }

    pub fn set_i32(&mut self, group: &[&str], key: &str, value: i32) {
        self.set_encoded(group, key, value.to_string());
    }

    /// The shortest text that reads back to the same value (see `format_double`).
    pub fn set_f64(&mut self, group: &[&str], key: &str, value: f64) {
        self.set_encoded(group, key, format_double(value));
    }

    pub fn set_string_list(&mut self, group: &[&str], key: &str, items: &[String]) {
        self.set_encoded(group, key, escape_value(&encode_list(items)));
    }

    /// `value` is the text as the file has it.
    fn set_encoded(&mut self, group: &[&str], key: &str, value: String) {
        self.pending_mutations.push(Mutation::SetEncoded {
            group: group.iter().map(|name| (*name).to_owned()).collect(),
            key: key.to_owned(),
            value: value.clone(),
        });
        if let Some(entry) = self.find_entry_mut(group, key) {
            if entry.value != value {
                entry.line = format!("{}={}", escape_key(key), value);
                entry.value = value;
                self.changed = true;
            }
            return;
        }
        self.changed = true;
        let index = self.section_index_or_create(group);
        let section = &mut self.sections[index];
        let position = section
            .lines
            .iter()
            .rposition(|line| !matches!(line, Line::Raw(text) if text.trim().is_empty()))
            .map_or(0, |last| last + 1);
        let line = format!("{}={}", escape_key(key), value);
        section.lines.insert(
            position,
            Line::Entry(Entry {
                key: key.to_owned(),
                value,
                line,
            }),
        );
    }

    fn find_entry_mut(&mut self, group: &[&str], key: &str) -> Option<&mut Entry> {
        self.sections
            .iter_mut()
            .rev()
            .filter(|section| same_path(&section.path, group))
            .flat_map(|section| section.lines.iter_mut().rev())
            .find_map(|line| match line {
                Line::Entry(entry) if entry.key == key => Some(entry),
                _ => None,
            })
    }

    /// The last section of the group. A new section goes to the end of the file, after a blank line.
    fn section_index_or_create(&mut self, group: &[&str]) -> usize {
        if let Some(index) = self
            .sections
            .iter()
            .rposition(|section| same_path(&section.path, group))
        {
            return index;
        }
        if group.is_empty() {
            self.sections.insert(
                0,
                Section {
                    path: Vec::new(),
                    header: None,
                    lines: Vec::new(),
                },
            );
            return 0;
        }
        if let Some(last) = self.sections.last_mut() {
            let ends_blank =
                matches!(last.lines.last(), Some(Line::Raw(text)) if text.trim().is_empty());
            let is_empty = last.lines.is_empty() && last.header.is_none();
            if !ends_blank && !is_empty {
                last.lines.push(Line::Raw(String::new()));
            }
        }
        let path: Vec<String> = group.iter().map(|name| (*name).to_owned()).collect();
        let header = header_text(&path);
        self.sections.push(Section {
            path,
            header: Some(header),
            lines: Vec::new(),
        });
        self.sections.len() - 1
    }

    /// Remove every line of the key. A missing key is not an error.
    pub fn delete_key(&mut self, group: &[&str], key: &str) {
        self.pending_mutations.push(Mutation::DeleteKey {
            group: group.iter().map(|name| (*name).to_owned()).collect(),
            key: key.to_owned(),
        });
        if self.has_key(group, key) {
            self.changed = true;
        }
        for section in self
            .sections
            .iter_mut()
            .filter(|section| same_path(&section.path, group))
        {
            section
                .lines
                .retain(|line| !matches!(line, Line::Entry(entry) if entry.key == key));
        }
    }

    /// Remove the group and all its child groups, with their comments.
    pub fn delete_group(&mut self, group: &[&str]) {
        self.pending_mutations.push(Mutation::DeleteGroup {
            group: group.iter().map(|name| (*name).to_owned()).collect(),
        });
        let removes_something = self.sections.iter().any(|section| {
            starts_with_path(&section.path, group)
                && (section.header.is_some()
                    || section
                        .lines
                        .iter()
                        .any(|line| matches!(line, Line::Entry(_))))
        });
        if removes_something {
            self.changed = true;
        }
        if group.is_empty() {
            self.sections.clear();
            self.sections.push(Section {
                path: Vec::new(),
                header: None,
                lines: Vec::new(),
            });
            return;
        }
        self.sections
            .retain(|section| !starts_with_path(&section.path, group));
    }
}
