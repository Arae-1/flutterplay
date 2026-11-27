// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinestorage.cpp.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use flutterplay_offline::{MoveProgress, OfflineStorage, RootProblem};
use tempfile::TempDir;

fn make_file(storage: &OfflineStorage, relative: &str, size: usize) -> String {
    let path = storage.absolute_path(relative);
    assert!(!path.is_empty());
    storage
        .write_file(&path, &vec![b'x'; size])
        .expect("write file");
    path
}

fn collect_files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            collect_files(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn files_below(folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_files(folder, folder, &mut out);
    out.sort();
    out
}

fn is_lower_hex_str(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn the_name_of_a_song_file_does_not_come_from_the_server() {
    let path = OfflineStorage::relative_song_path("../../etc/passwd", "FLAC");
    let parts: Vec<&str> = path.split('/').collect();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], "media");
    assert_eq!(parts[1].len(), 2);
    assert!(is_lower_hex_str(parts[1]));
    assert_eq!(parts[2].len(), 2);
    assert!(is_lower_hex_str(parts[2]));
    let (hash, ext) = parts[3].split_once('.').unwrap();
    assert_eq!(hash.len(), 32);
    assert!(is_lower_hex_str(hash));
    assert_eq!(ext, "flac");
    assert!(!path.contains(".."));
    assert!(!path.contains("passwd"));
}

#[test]
fn the_path_is_stable_and_differs_for_each_id() {
    let a = OfflineStorage::relative_song_path("abc", "mp3");
    assert_eq!(OfflineStorage::relative_song_path("abc", "mp3"), a);
    assert_ne!(OfflineStorage::relative_song_path("abd", "mp3"), a);
    assert_ne!(
        OfflineStorage::relative_song_path("aB", "mp3").to_lowercase(),
        OfflineStorage::relative_song_path("Ab", "mp3").to_lowercase()
    );
}

#[test]
fn a_suffix_that_is_not_safe_becomes_bin() {
    let cases = [
        ("", "bin"),
        ("a/b", "bin"),
        ("..", "bin"),
        ("abcdefghi", "bin"),
        ("m p3", "bin"),
        ("MP3", "mp3"),
        ("abcdefgh", "abcdefgh"),
    ];
    for (suffix, expected) in cases {
        let rel = OfflineStorage::relative_song_path("id", suffix);
        assert!(rel.ends_with(&format!(".{expected}")), "{rel}");
    }
}

#[test]
fn a_cover_path_has_no_suffix() {
    let path = OfflineStorage::relative_cover_path("al-1");
    let parts: Vec<&str> = path.split('/').collect();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], "covers");
    assert_eq!(parts[1].len(), 2);
    assert_eq!(parts[2].len(), 2);
    assert_eq!(parts[3].len(), 32);
    assert!(is_lower_hex_str(parts[3]));
}

#[test]
fn only_a_path_of_the_layout_becomes_absolute() {
    let song_rel = OfflineStorage::relative_song_path("s", "flac");
    let cover_rel = OfflineStorage::relative_cover_path("c");
    let part_rel = format!("{song_rel}.part");
    let cases = [
        (song_rel.as_str(), true),
        (cover_rel.as_str(), true),
        ("", false),
        ("../x", false),
        ("media/../../x", false),
        ("/etc/passwd", false),
        ("other/ab/cd/0123456789abcdef0123456789abcdef.mp3", false),
        (part_rel.as_str(), false),
    ];
    let storage = OfflineStorage::new("/root", "p1");
    for (relative, allowed) in cases {
        let abs = storage.absolute_path(relative);
        assert_eq!(!abs.is_empty(), allowed, "relative={relative:?}");
        if allowed {
            assert_eq!(abs, format!("/root/p1/{relative}"));
        }
    }
}

#[test]
fn a_profile_id_that_is_not_safe_is_not_allowed() {
    let relative = OfflineStorage::relative_song_path("s", "flac");
    for id in ["", "../x", "a/b", "a b"] {
        let storage = OfflineStorage::new("/root", id);
        assert!(!storage.is_valid());
        assert!(storage.profile_directory().is_empty());
        assert!(storage.absolute_path(&relative).is_empty());
    }
    assert!(OfflineStorage::new("/root", "3f2a-b_C").is_valid());
}

#[test]
fn a_file_is_written_through_a_part_file() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let final_path = storage.absolute_path(&OfflineStorage::relative_song_path("s", "flac"));
    storage.make_parent_directory(&final_path).unwrap();

    let part = OfflineStorage::part_path(&final_path);
    assert_eq!(part, format!("{final_path}.part"));
    fs::write(&part, b"hello").unwrap();
    assert!(!Path::new(&final_path).exists());

    storage.commit(&part, &final_path, 5).unwrap();
    assert!(!Path::new(&part).exists());
    assert_eq!(fs::read(&final_path).unwrap(), b"hello");
}

#[test]
fn a_commit_replaces_an_existing_file() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let final_path = storage.absolute_path(&OfflineStorage::relative_song_path("s", "flac"));
    storage.write_file(&final_path, b"old").unwrap();
    storage.write_file(&final_path, b"new content").unwrap();
    assert_eq!(fs::read(&final_path).unwrap(), b"new content");
    assert!(storage.part_files().is_empty());
}

#[test]
fn a_commit_with_a_wrong_size_keeps_the_old_file_and_the_part_file() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let final_path = storage.absolute_path(&OfflineStorage::relative_song_path("s", "flac"));
    storage.write_file(&final_path, b"old").unwrap();

    let part = OfflineStorage::part_path(&final_path);
    fs::write(&part, b"cut").unwrap();

    let err = storage.commit(&part, &final_path, 100).unwrap_err();
    assert!(!err.message.is_empty());
    assert!(Path::new(&part).exists());
    assert_eq!(fs::read(&final_path).unwrap(), b"old");
    assert!(
        storage
            .commit(&format!("{part}-none"), &final_path, -1)
            .is_err()
    );
}

#[test]
fn a_write_in_a_folder_that_cannot_be_made_fails() {
    let dir = TempDir::new().unwrap();
    File::create(dir.path().join("p1")).unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let final_path = storage.absolute_path(&OfflineStorage::relative_song_path("s", "flac"));
    let err = storage.write_file(&final_path, b"x").unwrap_err();
    assert!(!err.message.is_empty());
}

#[test]
fn removing_a_file_removes_the_empty_folders_but_not_media() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let first = make_file(&storage, &OfflineStorage::relative_song_path("a", "mp3"), 3);
    storage.remove_file(&first).unwrap();
    assert!(!Path::new(&first).exists());
    let media_dir = PathBuf::from(storage.profile_directory()).join("media");
    assert!(media_dir.exists());
    assert_eq!(fs::read_dir(&media_dir).unwrap().count(), 0);
    storage.remove_file(&first).unwrap();
}

#[test]
fn a_folder_with_another_file_stays() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let relative = OfflineStorage::relative_song_path("a", "mp3");
    let first = make_file(&storage, &relative, 3);
    let other = Path::new(&first).parent().unwrap().join("other.txt");
    File::create(&other).unwrap();
    storage.remove_file(&first).unwrap();
    assert!(other.exists());
}

#[test]
fn the_used_size_counts_all_files_of_the_profile() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let second = OfflineStorage::new(dir.path().to_str().unwrap(), "p2");
    assert_eq!(storage.used_bytes(), 0);
    make_file(
        &storage,
        &OfflineStorage::relative_song_path("a", "mp3"),
        10,
    );
    make_file(&storage, &OfflineStorage::relative_cover_path("c"), 5);
    make_file(
        &second,
        &OfflineStorage::relative_song_path("a", "mp3"),
        100,
    );
    assert_eq!(storage.used_bytes(), 15);
    assert_eq!(second.used_bytes(), 100);
}

#[test]
fn orphans_and_part_files_are_listed() {
    let dir = TempDir::new().unwrap();
    let storage = OfflineStorage::new(dir.path().to_str().unwrap(), "p1");
    let known = OfflineStorage::relative_song_path("known", "mp3");
    let orphan = OfflineStorage::relative_song_path("orphan", "flac");
    make_file(&storage, &known, 1);
    make_file(&storage, &orphan, 1);
    let part_final = storage.absolute_path(&OfflineStorage::relative_song_path("running", "mp3"));
    storage.make_parent_directory(&part_final).unwrap();
    File::create(OfflineStorage::part_path(&part_final)).unwrap();

    assert_eq!(
        storage.orphan_files(&HashSet::from([known.clone()])),
        vec![orphan.clone()]
    );
    assert!(
        storage
            .orphan_files(&HashSet::from([known, orphan]))
            .is_empty()
    );
    let parts = storage.part_files();
    assert_eq!(parts.len(), 1);
    assert!(parts[0].ends_with(".mp3.part"));
    assert!(
        storage
            .orphan_files(&HashSet::new())
            .into_iter()
            .all(|p| !p.contains(".part"))
    );
}

#[test]
fn a_root_is_checked() {
    let dir = TempDir::new().unwrap();
    assert_eq!(
        OfflineStorage::check_root(dir.path().to_str().unwrap(), false),
        RootProblem::None
    );
    assert_eq!(
        OfflineStorage::check_root("relative", false),
        RootProblem::NotAbsolute
    );

    let file = dir.path().join("a-file");
    File::create(&file).unwrap();
    assert_eq!(
        OfflineStorage::check_root(file.to_str().unwrap(), false),
        RootProblem::NotADirectory
    );

    let nested = dir.path().join("new/nested");
    assert_eq!(
        OfflineStorage::check_root(nested.to_str().unwrap(), false),
        RootProblem::None
    );
    assert!(!nested.exists());
    assert_eq!(
        OfflineStorage::check_root(nested.to_str().unwrap(), true),
        RootProblem::None
    );
    assert!(nested.is_dir());
    let blocked = file.join("below");
    assert_eq!(
        OfflineStorage::check_root(blocked.to_str().unwrap(), true),
        RootProblem::CannotCreate
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_is_found() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

    let can_write_anyway = tempfile::NamedTempFile::new_in(&locked).is_ok();
    if can_write_anyway {
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    assert_eq!(
        OfflineStorage::check_root(locked.to_str().unwrap(), false),
        RootProblem::NotWritable
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn the_free_space_is_known_also_for_a_folder_that_does_not_exist() {
    let dir = TempDir::new().unwrap();
    assert!(OfflineStorage::free_bytes(dir.path().to_str().unwrap()) > 0);
    assert!(OfflineStorage::free_bytes(dir.path().join("a/b/c").to_str().unwrap()) > 0);
}

#[test]
fn copy_root_copies_the_files_of_all_profiles_and_keeps_the_old_files() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let one = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    let two = OfflineStorage::new(from.path().to_str().unwrap(), "p2");
    let song_a = OfflineStorage::relative_song_path("a", "mp3");
    let song_b = OfflineStorage::relative_song_path("b", "flac");
    let cover = OfflineStorage::relative_cover_path("c");
    make_file(&one, &song_a, 1000);
    make_file(&one, &cover, 10);
    make_file(&two, &song_b, 2000);
    File::create(from.path().join("notes.txt")).unwrap();
    let before = files_below(from.path());

    let mut steps: Vec<MoveProgress> = Vec::new();
    let result = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |progress| steps.push(*progress),
        || false,
    );
    assert!(result.ok, "{}", result.error);
    assert_eq!(result.progress.files_done, 3);
    assert_eq!(result.progress.files_total, 3);
    assert_eq!(result.progress.bytes_done, 3010);
    assert_eq!(steps.len(), 3);
    assert_eq!(steps.last().unwrap().bytes_done, 3010);
    assert_eq!(files_below(from.path()), before);

    let mut expected = vec![
        format!("p1/{cover}"),
        format!("p1/{song_a}"),
        format!("p2/{song_b}"),
    ];
    expected.sort();
    assert_eq!(files_below(to.path()), expected);
    assert_eq!(
        fs::metadata(OfflineStorage::new(to.path().to_str().unwrap(), "p2").absolute_path(&song_b))
            .unwrap()
            .len(),
        2000
    );
    assert!(!to.path().join("notes.txt").exists());
    assert!(
        OfflineStorage::new(to.path().to_str().unwrap(), "p1")
            .part_files()
            .is_empty()
    );
}

#[test]
fn remove_root_removes_only_offline_files() {
    let root = TempDir::new().unwrap();
    let one = OfflineStorage::new(root.path().to_str().unwrap(), "p1");
    let song = OfflineStorage::relative_song_path("a", "mp3");
    make_file(&one, &song, 5);
    let part_final = one.absolute_path(&OfflineStorage::relative_song_path("b", "mp3"));
    one.make_parent_directory(&part_final).unwrap();
    File::create(OfflineStorage::part_path(&part_final)).unwrap();
    File::create(root.path().join("notes.txt")).unwrap();

    OfflineStorage::remove_root(root.path().to_str().unwrap()).unwrap();
    assert_eq!(files_below(root.path()), vec!["notes.txt".to_owned()]);
    assert!(!Path::new(&one.profile_directory()).exists());
}

#[test]
fn a_cancel_in_the_middle_leaves_the_old_folder_complete_and_the_new_folder_empty() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let one = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    for id in ["a", "b", "c", "d"] {
        make_file(&one, &OfflineStorage::relative_song_path(id, "mp3"), 100);
    }
    let before = files_below(from.path());

    let done = std::cell::Cell::new(0);
    let result = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |progress| done.set(progress.files_done),
        || done.get() >= 2,
    );
    assert!(!result.ok);
    assert!(result.cancelled);
    assert_eq!(done.get(), 2);
    assert_eq!(files_below(from.path()), before);
    assert!(files_below(to.path()).is_empty());
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 0);
}

#[test]
fn a_failure_in_the_middle_leaves_the_old_folder_complete_and_the_new_folder_empty() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let source = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    let mut relatives = Vec::new();
    for id in ["a", "b", "c", "d"] {
        let rel = OfflineStorage::relative_song_path(id, "mp3");
        make_file(&source, &rel, 100);
        relatives.push(rel);
    }
    let before = files_below(from.path());
    let blocked =
        OfflineStorage::new(to.path().to_str().unwrap(), "p1").absolute_path(&relatives[2]);
    fs::create_dir_all(&blocked).unwrap();

    let result = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |_| {},
        || false,
    );
    assert!(!result.ok);
    assert!(!result.cancelled);
    assert!(!result.error.is_empty());
    assert_eq!(files_below(from.path()), before);
    assert!(files_below(to.path()).is_empty());
    assert!(Path::new(&blocked).is_dir());
}

#[test]
fn a_file_that_is_already_in_the_new_folder_stays_after_a_failure() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let source = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    let target = OfflineStorage::new(to.path().to_str().unwrap(), "p1");
    let relative = OfflineStorage::relative_song_path("a", "mp3");
    let other = OfflineStorage::relative_song_path("b", "mp3");
    make_file(&source, &relative, 50);
    make_file(&source, &other, 50);
    make_file(&target, &relative, 50);

    let cancelled = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |_| {},
        || true,
    );
    assert!(cancelled.cancelled);
    assert!(Path::new(&target.absolute_path(&relative)).exists());
    assert!(!Path::new(&target.absolute_path(&other)).exists());

    let again = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |_| {},
        || false,
    );
    assert!(again.ok, "{}", again.error);
    assert!(Path::new(&target.absolute_path(&other)).exists());
}

#[test]
fn a_file_in_the_new_folder_with_another_size_stops_the_move() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let source = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    let target = OfflineStorage::new(to.path().to_str().unwrap(), "p1");
    let relative = OfflineStorage::relative_song_path("a", "mp3");
    make_file(&source, &relative, 50);
    make_file(&target, &relative, 7);

    let result = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |_| {},
        || false,
    );
    assert!(!result.ok);
    assert_eq!(
        fs::metadata(target.absolute_path(&relative)).unwrap().len(),
        7
    );
}

#[test]
fn the_new_folder_shall_not_be_the_old_one_or_inside_it() {
    let from = TempDir::new().unwrap();
    let source = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    make_file(&source, &OfflineStorage::relative_song_path("a", "mp3"), 5);
    let from_str = from.path().to_str().unwrap();
    let inside = from.path().join("inside");
    let p1 = from.path().join("p1");

    assert!(!OfflineStorage::copy_root(from_str, from_str, |_| {}, || false).ok);
    assert!(!OfflineStorage::copy_root(from_str, inside.to_str().unwrap(), |_| {}, || false).ok);
    assert!(!OfflineStorage::copy_root(p1.to_str().unwrap(), from_str, |_| {}, || false).ok);
    assert!(!inside.exists() || files_below(&inside).is_empty());
}

#[test]
fn the_move_is_followed_by_the_removal_of_the_old_files() {
    let from = TempDir::new().unwrap();
    let to = TempDir::new().unwrap();
    let source = OfflineStorage::new(from.path().to_str().unwrap(), "p1");
    let relative = OfflineStorage::relative_song_path("a", "mp3");
    make_file(&source, &relative, 5);
    let result = OfflineStorage::copy_root(
        from.path().to_str().unwrap(),
        to.path().to_str().unwrap(),
        |_| {},
        || false,
    );
    assert!(result.ok);
    OfflineStorage::remove_root(from.path().to_str().unwrap()).unwrap();
    assert!(files_below(from.path()).is_empty());
    assert_eq!(
        fs::metadata(
            OfflineStorage::new(to.path().to_str().unwrap(), "p1").absolute_path(&relative)
        )
        .unwrap()
        .len(),
        5
    );
    let _ = File::create(from.path().join("done")).unwrap().flush();
}
