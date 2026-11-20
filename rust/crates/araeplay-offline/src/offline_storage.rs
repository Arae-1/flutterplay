// SPDX-License-Identifier: GPL-3.0-or-later
//! Filesystem layout, atomic writes, cleanup, and root folder moves for offline files.

use std::collections::HashSet;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use crate::offline_settings::clean_path;

static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

const PART_SUFFIX: &str = ".part";
const MEDIA_FOLDER: &str = "media";
const COVERS_FOLDER: &str = "covers";
const COPY_CHUNK: usize = 1 << 20;

/// Problem found when validating a root storage folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RootProblem {
    None,
    NotAbsolute,
    NotADirectory,
    CannotCreate,
    NotWritable,
}

/// Progress reported during [`OfflineStorage::copy_root`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MoveProgress {
    pub files_done: i32,
    pub files_total: i32,
    pub bytes_done: i64,
    pub bytes_total: i64,
}

/// Final outcome of [`OfflineStorage::copy_root`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MoveResult {
    pub ok: bool,
    pub cancelled: bool,
    pub error: String,
    pub progress: MoveProgress,
}

/// Filesystem error carrying an optional disk-full flag.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct StorageIoError {
    pub disk_full: bool,
    pub message: String,
}

impl StorageIoError {
    pub(crate) fn from_io(prefix: &str, err: &io::Error) -> Self {
        Self {
            disk_full: is_disk_full(err),
            message: format!("{prefix}: {err}"),
        }
    }

    pub(crate) fn msg(message: impl Into<String>) -> Self {
        Self {
            disk_full: false,
            message: message.into(),
        }
    }
}

pub(crate) fn is_disk_full(err: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(err.raw_os_error(), Some(code) if code == libc::ENOSPC || code == libc::EDQUOT)
    }
    #[cfg(not(unix))]
    {
        let _ = err;
        false
    }
}

fn is_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_layout_path(relative: &str) -> bool {
    let rest = if let Some(r) = relative.strip_prefix("media/") {
        r
    } else if let Some(r) = relative.strip_prefix("covers/") {
        r
    } else {
        return false;
    };
    let mut parts = rest.split('/');
    let (Some(xx), Some(yy), Some(file), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    if xx.len() != 2 || !is_lower_hex(xx) || yy.len() != 2 || !is_lower_hex(yy) {
        return false;
    }
    match file.split_once('.') {
        Some((hash, ext)) => {
            hash.len() == 32
                && is_lower_hex(hash)
                && (1..=8).contains(&ext.len())
                && ext
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        }
        None => file.len() == 32 && is_lower_hex(file),
    }
}

fn hash_name(id: &str) -> String {
    let digest = Sha256::digest(id.as_bytes());
    let mut out = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn fanned_path(folder: &str, name: &str) -> String {
    format!("{folder}/{}/{}/{name}", &name[..2], &name[2..4])
}

fn sync_file(path: &Path) {
    if let Ok(file) = File::open(path) {
        let _ = file.sync_all();
    }
}

fn sync_dir(path: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(path) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn commit_file(part: &str, final_path: &str, expected_size: i64) -> Result<(), StorageIoError> {
    let part_p = Path::new(part);
    let Ok(meta) = fs::metadata(part_p) else {
        return Err(StorageIoError::msg(format!(
            "The part file {part} does not exist."
        )));
    };
    if !meta.is_file() {
        return Err(StorageIoError::msg(format!(
            "The part file {part} does not exist."
        )));
    }
    if expected_size >= 0 && meta.len() != expected_size as u64 {
        return Err(StorageIoError::msg(format!(
            "The part file has {} bytes. It shall have {expected_size} bytes.",
            meta.len()
        )));
    }
    sync_file(part_p);
    if let Err(err) = fs::rename(part_p, Path::new(final_path)) {
        return Err(StorageIoError {
            disk_full: is_disk_full(&err),
            message: format!("The file {part} cannot be renamed to {final_path}: {err}"),
        });
    }
    if let Some(parent) = Path::new(final_path).parent() {
        sync_dir(parent);
    }
    Ok(())
}

struct ManagedFile {
    relative_path: String,
    size: i64,
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            collect_files_recursive(&path, out);
        } else if ft.is_file() || ft.is_symlink() {
            out.push(path);
        }
    }
}

fn managed_files(root: &str) -> Vec<ManagedFile> {
    let mut files = Vec::new();
    let root_path = Path::new(root);
    let Ok(entries) = fs::read_dir(root_path) else {
        return files;
    };
    let mut profiles: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let ft = entry.file_type().ok()?;
            if !ft.is_dir() {
                return None;
            }
            let name = entry.file_name().to_str()?.to_owned();
            is_profile_id(&name).then_some(name)
        })
        .collect();
    profiles.sort();

    for profile in profiles {
        let profile_dir = root_path.join(&profile);
        let mut raw_files = Vec::new();
        collect_files_recursive(&profile_dir, &mut raw_files);
        for path in raw_files {
            let Ok(rel) = path.strip_prefix(&profile_dir) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if is_layout_path(&rel_str) {
                let size = fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
                files.push(ManagedFile {
                    relative_path: format!("{profile}/{rel_str}"),
                    size,
                });
            }
        }
    }
    files
}

fn remove_empty_tree(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            remove_empty_tree(&entry.path());
        }
    }
    fs::remove_dir(path).is_ok()
}

fn remove_empty_parents(file_path: &str, stop: &str) {
    let stop_prefix = format!("{stop}/");
    let mut current = Path::new(file_path).parent().map(Path::to_path_buf);
    while let Some(dir) = current {
        let dir_str = dir.to_string_lossy().replace('\\', "/");
        if dir_str == stop || !dir_str.starts_with(&stop_prefix) {
            break;
        }
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
}

fn canonical_or_clean(path: &str) -> String {
    fs::canonicalize(path)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean_path(path))
}

fn nearest_existing_path(path: &str) -> String {
    let mut current = clean_path(path);
    if current.is_empty() {
        return "/".to_owned();
    }
    while !Path::new(&current).exists() {
        match current.rfind('/') {
            Some(0) | None => return "/".to_owned(),
            Some(pos) => current.truncate(pos),
        }
    }
    current
}

fn contains(outer: &str, inner: &str) -> bool {
    inner == outer || inner.starts_with(&format!("{outer}/"))
}

fn is_dir_writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        unsafe { libc::access(c_path.as_ptr(), libc::W_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        tempfile::NamedTempFile::new_in(path).is_ok()
    }
}

/// Manages the offline cache files of one server profile inside a root directory.
///
/// Layout: `<root>/<profile-id>/media/<xx>/<yy>/<name>.<suffix>` for songs and
/// `<root>/<profile-id>/covers/<xx>/<yy>/<name>` for covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineStorage {
    root: String,
    profile_id: String,
}

impl OfflineStorage {
    /// Create a storage view for `root` and `profile_id`.
    /// An invalid `profile_id` produces an invalid storage whose path helpers return empty strings.
    pub fn new(root: &str, profile_id: &str) -> Self {
        Self {
            root: clean_path(root),
            profile_id: if is_profile_id(profile_id) {
                profile_id.to_owned()
            } else {
                String::new()
            },
        }
    }

    /// Return `true` when `profile_id` is valid.
    pub fn is_valid(&self) -> bool {
        !self.profile_id.is_empty()
    }

    /// Return the cleaned root directory.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// Return `<root>/<profile-id>`, or empty when invalid.
    pub fn profile_directory(&self) -> String {
        if !self.is_valid() {
            return String::new();
        }
        if self.root.is_empty() {
            return format!("/{}", self.profile_id);
        }
        if self.root == "/" {
            format!("/{}", self.profile_id)
        } else {
            format!("{}/{}", self.root, self.profile_id)
        }
    }

    /// Return the relative path for a song file. Invalid suffixes fall back to `"bin"`.
    pub fn relative_song_path(song_id: &str, suffix: &str) -> String {
        let lower = suffix.to_ascii_lowercase();
        let safe_suffix = if (1..=8).contains(&lower.len())
            && lower
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        {
            lower.as_str()
        } else {
            "bin"
        };
        format!(
            "{}.{safe_suffix}",
            fanned_path(MEDIA_FOLDER, &hash_name(song_id))
        )
    }

    /// Return the relative path for a cover art file.
    pub fn relative_cover_path(cover_art_id: &str) -> String {
        fanned_path(COVERS_FOLDER, &hash_name(cover_art_id))
    }

    /// Return the absolute path for a database relative path matching the offline layout.
    pub fn absolute_path(&self, relative_path: &str) -> String {
        if !self.is_valid() || !is_layout_path(relative_path) {
            return String::new();
        }
        format!("{}/{relative_path}", self.profile_directory())
    }

    /// Return the temporary `.part` path for `final_path`.
    pub fn part_path(final_path: &str) -> String {
        format!("{final_path}{PART_SUFFIX}")
    }

    /// Commit `part_file_path` to `final_file_path`, verifying `expected_size` when `>= 0`.
    pub fn commit(
        &self,
        part_file_path: &str,
        final_file_path: &str,
        expected_size: i64,
    ) -> Result<(), StorageIoError> {
        commit_file(part_file_path, final_file_path, expected_size)
    }

    /// Create the parent directory of `file_path`.
    pub fn make_parent_directory(&self, file_path: &str) -> Result<(), StorageIoError> {
        let Some(parent) = Path::new(file_path).parent() else {
            return Err(StorageIoError::msg(format!(
                "The folder for {file_path} cannot be created."
            )));
        };
        fs::create_dir_all(parent).map_err(|err| {
            StorageIoError::from_io(
                &format!("The folder {} cannot be created", parent.display()),
                &err,
            )
        })
    }

    /// Atomically write `data` to `final_file_path` through its `.part` file.
    pub fn write_file(&self, final_file_path: &str, data: &[u8]) -> Result<(), StorageIoError> {
        self.make_parent_directory(final_file_path)?;
        let part = Self::part_path(final_file_path);
        let write_result = (|| -> Result<(), StorageIoError> {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&part)
                .map_err(|err| {
                    StorageIoError::from_io(&format!("The file {part} cannot be written"), &err)
                })?;
            file.write_all(data).map_err(|err| {
                StorageIoError::from_io(&format!("The file {part} cannot be written"), &err)
            })?;
            file.flush().map_err(|err| {
                StorageIoError::from_io(&format!("The file {part} cannot be written"), &err)
            })?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&part);
            return Err(err);
        }
        if let Err(err) = commit_file(&part, final_file_path, data.len() as i64) {
            let _ = fs::remove_file(&part);
            return Err(err);
        }
        Ok(())
    }

    /// Remove `file_path` and empty parent folders inside `media` and `covers`.
    pub fn remove_file(&self, file_path: &str) -> Result<(), String> {
        let path = Path::new(file_path);
        if path.symlink_metadata().is_ok()
            && let Err(err) = fs::remove_file(path)
        {
            return Err(format!("The file {file_path} cannot be removed: {err}"));
        }
        let profile = self.profile_directory();
        for folder in [MEDIA_FOLDER, COVERS_FOLDER] {
            remove_empty_parents(file_path, &format!("{profile}/{folder}"));
        }
        Ok(())
    }

    /// Return the total byte size of all files in the profile directory.
    pub fn used_bytes(&self) -> i64 {
        let profile_dir = self.profile_directory();
        if profile_dir.is_empty() {
            return 0;
        }
        let base = Path::new(&profile_dir);
        let mut files = Vec::new();
        collect_files_recursive(base, &mut files);
        files
            .into_iter()
            .filter_map(|p| fs::metadata(p).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len() as i64)
            .sum()
    }

    /// Return sorted relative paths of non-part files that are not in `known`.
    pub fn orphan_files(&self, known: &HashSet<String>) -> Vec<String> {
        let profile_dir = self.profile_directory();
        if profile_dir.is_empty() {
            return Vec::new();
        }
        let base = Path::new(&profile_dir);
        let mut files = Vec::new();
        collect_files_recursive(base, &mut files);
        let mut orphans = Vec::new();
        for path in files {
            let Ok(rel) = path.strip_prefix(base) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if !rel_str.ends_with(PART_SUFFIX) && !known.contains(&rel_str) {
                orphans.push(rel_str);
            }
        }
        orphans.sort();
        orphans
    }

    /// Return sorted relative paths of `.part` files in the profile directory.
    pub fn part_files(&self) -> Vec<String> {
        let profile_dir = self.profile_directory();
        if profile_dir.is_empty() {
            return Vec::new();
        }
        let base = Path::new(&profile_dir);
        let mut files = Vec::new();
        collect_files_recursive(base, &mut files);
        let mut parts = Vec::new();
        for path in files {
            let Ok(rel) = path.strip_prefix(base) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.ends_with(PART_SUFFIX) {
                parts.push(rel_str);
            }
        }
        parts.sort();
        parts
    }

    /// Check whether `root` is usable as a storage folder, creating it when `create` is `true`.
    pub fn check_root(root: &str, create: bool) -> RootProblem {
        let path = Path::new(root);
        if !path.is_absolute() {
            return RootProblem::NotAbsolute;
        }
        if let Ok(meta) = fs::symlink_metadata(path) {
            if !meta.is_dir() {
                return RootProblem::NotADirectory;
            }
        } else if create {
            if fs::create_dir_all(path).is_err() {
                return RootProblem::CannotCreate;
            }
        } else {
            let nearest = nearest_existing_path(root);
            let nearest_path = Path::new(&nearest);
            return if nearest_path.is_dir() && is_dir_writable(nearest_path) {
                RootProblem::None
            } else {
                RootProblem::CannotCreate
            };
        }

        let seq = PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
        let probe = path.join(format!(".araeplay-probe-{}-{seq}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(file) => {
                drop(file);
                let _ = fs::remove_file(&probe);
                RootProblem::None
            }
            Err(_) => RootProblem::NotWritable,
        }
    }

    /// Return available bytes on the filesystem containing `root` or its nearest existing parent.
    pub fn free_bytes(root: &str) -> i64 {
        let nearest = nearest_existing_path(root);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            let Ok(c_path) = CString::new(Path::new(&nearest).as_os_str().as_bytes()) else {
                return -1;
            };
            let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
            let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
            if rc != 0 {
                return -1;
            }
            let block_size = if stat.f_frsize > 0 {
                stat.f_frsize as u128
            } else {
                stat.f_bsize as u128
            };
            let avail = (stat.f_bavail as u128).saturating_mul(block_size);
            i64::try_from(avail).unwrap_or(i64::MAX)
        }
        #[cfg(not(unix))]
        {
            let _ = nearest;
            -1
        }
    }

    /// Copy all managed offline files from `from_root` to `to_root` with rollback on failure or cancel.
    pub fn copy_root(
        from_root: &str,
        to_root: &str,
        mut progress: impl FnMut(&MoveProgress),
        mut cancelled: impl FnMut() -> bool,
    ) -> MoveResult {
        let mut result = MoveResult::default();
        let from = clean_path(from_root);
        let to = clean_path(to_root);
        let from_canon = canonical_or_clean(&from);
        let to_canon = canonical_or_clean(&to);
        if contains(&from_canon, &to_canon) || contains(&to_canon, &from_canon) {
            result.error =
                "The new folder and the old folder shall not be the same and shall not hold each other."
                    .to_owned();
            return result;
        }
        if Self::check_root(&to, true) != RootProblem::None {
            result.error = format!("The folder {to} cannot be used.");
            return result;
        }

        let files = managed_files(&from);
        result.progress.files_total = files.len() as i32;
        result.progress.bytes_total = files.iter().map(|f| f.size).sum();

        let free = Self::free_bytes(&to);
        if free >= 0 && free < result.progress.bytes_total {
            result.error = format!(
                "The new folder has {free} free bytes. The files need {} bytes.",
                result.progress.bytes_total
            );
            return result;
        }

        let mut created: Vec<String> = Vec::new();
        let mut open_part = String::new();
        let rollback = |open_part: &str, created: &[String]| {
            if !open_part.is_empty() {
                let _ = fs::remove_file(open_part);
            }
            for path in created {
                let _ = fs::remove_file(path);
                remove_empty_parents(path, &to);
            }
            if !open_part.is_empty() {
                remove_empty_parents(open_part, &to);
            }
        };

        let mut buf = vec![0u8; COPY_CHUNK];
        for file in &files {
            if cancelled() {
                rollback(&open_part, &created);
                result.cancelled = true;
                result.error = "The move was cancelled.".to_owned();
                return result;
            }
            let source = format!("{from}/{}", file.relative_path);
            let target = format!("{to}/{}", file.relative_path);
            let target_path = Path::new(&target);

            if let Ok(meta) = fs::symlink_metadata(target_path) {
                if !(!meta.file_type().is_symlink()
                    && meta.is_file()
                    && meta.len() as i64 == file.size)
                {
                    rollback(&open_part, &created);
                    result.error = format!("The path {target} in the new folder is in use.");
                    return result;
                }
            } else {
                let Some(parent) = target_path.parent() else {
                    rollback(&open_part, &created);
                    result.error = format!("The folder for {target} cannot be created.");
                    return result;
                };
                if fs::create_dir_all(parent).is_err() {
                    rollback(&open_part, &created);
                    result.error = format!("The folder {} cannot be created.", parent.display());
                    return result;
                }
                open_part = Self::part_path(&target);
                let mut stopped = false;
                let copy_ok = (|| -> Result<(), String> {
                    let mut input = File::open(&source)
                        .map_err(|_| format!("The file {source} cannot be copied."))?;
                    let mut output = OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .open(&open_part)
                        .map_err(|_| format!("The file {source} cannot be copied."))?;
                    loop {
                        if cancelled() {
                            stopped = true;
                            return Ok(());
                        }
                        let read = input
                            .read(&mut buf)
                            .map_err(|_| format!("The file {source} cannot be copied."))?;
                        if read == 0 {
                            break;
                        }
                        output
                            .write_all(&buf[..read])
                            .map_err(|_| format!("The file {source} cannot be copied."))?;
                    }
                    output
                        .flush()
                        .map_err(|_| format!("The file {source} cannot be copied."))?;
                    Ok(())
                })();
                if stopped {
                    rollback(&open_part, &created);
                    result.cancelled = true;
                    result.error = "The move was cancelled.".to_owned();
                    return result;
                }
                if let Err(err) = copy_ok {
                    rollback(&open_part, &created);
                    result.error = err;
                    return result;
                }
                if let Err(err) = commit_file(&open_part, &target, file.size) {
                    rollback(&open_part, &created);
                    result.error = err.message;
                    return result;
                }
                open_part.clear();
                created.push(target);
            }

            result.progress.files_done += 1;
            result.progress.bytes_done += file.size;
            progress(&result.progress);
        }

        result.ok = true;
        result
    }

    /// Remove all offline files and empty directories under `root`, keeping foreign files.
    pub fn remove_root(root: &str) -> Result<(), String> {
        let mut last_error: Option<String> = None;
        let clean = clean_path(root);
        for file in managed_files(&clean) {
            let path = format!("{clean}/{}", file.relative_path);
            if fs::remove_file(&path).is_err() {
                last_error = Some(format!("The file {path} cannot be removed."));
            }
        }
        let root_path = Path::new(&clean);
        if let Ok(entries) = fs::read_dir(root_path) {
            for entry in entries.flatten() {
                if !entry.file_type().is_ok_and(|ft| ft.is_dir()) {
                    continue;
                }
                let Some(profile) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if !is_profile_id(&profile) {
                    continue;
                }
                let profile_path = entry.path();
                for folder in [MEDIA_FOLDER, COVERS_FOLDER] {
                    let sub = profile_path.join(folder);
                    let mut files = Vec::new();
                    collect_files_recursive(&sub, &mut files);
                    for file in files {
                        if file.to_string_lossy().ends_with(PART_SUFFIX) {
                            let _ = fs::remove_file(file);
                        }
                    }
                    remove_empty_tree(&sub);
                }
                let _ = fs::remove_dir(&profile_path);
            }
        }
        match last_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}
