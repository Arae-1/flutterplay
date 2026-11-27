//! The cross test of the Rust crate and KConfig. The C++ test `tst_settingsgolden` reads `rust_written.ini`
//! with KConfig and AppSettings, and this test reads `kconfig_cpp_written.ini`, which KConfig wrote.
//! Run `FLUTTERPLAY_WRITE_GOLDEN=1 cargo test -p flutterplay_settings --test cross_kconfig` to write `rust_written.ini`.

use flutterplay_settings::SettingsFile;
use std::path::PathBuf;

const KCONFIG_WRITTEN: &str = include_str!("golden/kconfig_cpp_written.ini");
const RUST_WRITTEN: &str = include_str!("golden/rust_written.ini");

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join(name)
}

fn gains(first: &str, ninth: &str) -> Vec<String> {
    let mut values = vec!["0.00".to_owned(); 10];
    values[0] = first.to_owned();
    values[9] = ninth.to_owned();
    values
}

/// The values that the Rust side writes. The C++ test `tst_settingsgolden` reads the same values.
fn rust_values() -> SettingsFile {
    let mut file = SettingsFile::new();
    file.set_bool(&["SidePanel"], "Visible", true);
    file.set_string(&["SidePanel"], "Module", "queue");
    file.set_bool(&["SidePanel"], "QueueClockTimes", true);
    file.set_bool(&["General"], "CloseToTray", true);
    file.set_bool(&["General"], "ArtistImages", true);
    file.set_bool(&["General"], "ArtistInfo", false);
    file.set_bool(&["General"], "DynamicTheme", true);
    file.set_bool(&["Playback"], "NotifyOnSongChange", false);
    file.set_bool(&["Playback"], "NotifyGroupEvents", true);
    file.set_string(&["Sort"], "albumsField", "name");
    file.set_bool(&["Sort"], "albumsDescending", true);
    file.set_bool(&["MiniPlayer"], "Open", true);
    file.set_bool(&["MiniPlayer"], "KeepOnTop", true);
    file.set_i32(&["MiniPlayer"], "Width", 320);
    file.set_i32(&["MiniPlayer"], "X", 40);
    file.set_i32(&["MiniPlayer"], "Y", 60);
    file.set_i32(&["ColumnWidths"], "Title", 240);
    file.set_string(&["Offline"], "StorageDirectory", "/data/music cache");
    file.set_string(&["Offline"], "Quality", "original");
    file.set_bool(&["Offline"], "StorageChosen", true);
    file.set_bool(&["Offline"], "ManualOffline", true);
    let main_gains = gains("1.50", "-2.25");
    file.set_bool(&["Equalizer"], "Enabled", true);
    file.set_bool(&["Equalizer"], "AutoHeadroom", false);
    file.set_f64(&["Equalizer"], "Preamp", -3.5);
    file.set_string_list(&["Equalizer"], "Gains", &main_gains);
    file.set_string(&["Equalizer", "Preset0"], "Name", "Warm");
    file.set_f64(&["Equalizer", "Preset0"], "Preamp", 0.1);
    file.set_string_list(&["Equalizer", "Preset0"], "Gains", &gains("1.50", "0.00"));
    file.set_string(
        &["Equalizer", "Preset1"],
        "Name",
        "Names = with [odd] characters",
    );
    file.set_f64(&["Equalizer", "Preset1"], "Preamp", -3.5);
    file.set_string_list(&["Equalizer", "Preset1"], "Gains", &main_gains);
    file.set_string(&["ReplayGain"], "Mode", "track");
    file.set_f64(&["ReplayGain"], "Preamp", 1.5);
    file.set_f64(&["ReplayGain"], "Fallback", -0.1);
    file.set_bool(&["ReplayGain"], "PreventClipping", false);
    file.set_bool(&["Scrobbling"], "Enabled", false);
    file.set_bool(&["Scrobbling"], "PrivateMode", true);
    file.set_bool(&["Lyrics"], "LookupOnLrclib", true);
    file.set_i32(&["Streaming"], "MaxBitRate", 128);
    file.set_i32(&["Audio"], "CrossfadeSeconds", 3);
    file.set_bool(&["Queue"], "Restore", false);
    file.set_i32(&["Queue"], "WriteInterval", 30);
    file.set_string(&["Shortcuts"], "playPause", "Ctrl+Space");
    add_escape_cases(&mut file);
    file
}

/// The escape cases, the same as in the C++ writer of `tst_settingsgolden`.
fn add_escape_cases(file: &mut SettingsFile) {
    let group = ["Escapes"];
    file.set_string(&group, "lead", " a ");
    file.set_string(&group, "tab", "a\tb");
    file.set_string(&group, "eq", "x=y");
    file.set_string(&group, "bs", "a\\b");
    file.set_string_list(
        &group,
        "list",
        &["a,b".to_owned(), "c\\d".to_owned(), String::new()],
    );
    file.set_f64(&group, "small", 0.0001);
    file.set_f64(&group, "odd", 0.1 + 0.2);
    file.set_string(&group, " k ", "v");
    file.set_string(&group, "[k]", "v");
    file.set_string(&group, "a=b", "v");
}

#[test]
fn the_rust_writer_gives_the_golden_file() {
    let text = rust_values().to_text();
    if std::env::var_os("FLUTTERPLAY_WRITE_GOLDEN").is_some() {
        std::fs::write(golden_path("rust_written.ini"), &text).unwrap();
    }
    assert_eq!(text, RUST_WRITTEN);
}

#[test]
fn the_golden_file_of_the_rust_writer_reads_back_the_same_values() {
    let file = SettingsFile::parse(RUST_WRITTEN);
    assert_eq!(
        file.get_string_list(&["Equalizer"], "Gains"),
        Some(gains("1.50", "-2.25"))
    );
    assert_eq!(file.get_f64(&["Equalizer", "Preset0"], "Preamp"), Some(0.1));
}

#[test]
fn the_kconfig_file_gives_the_typed_values_that_the_cpp_writer_sets() {
    let file = SettingsFile::parse(KCONFIG_WRITTEN);
    assert_eq!(file.get_bool(&["SidePanel"], "Visible"), Some(true));
    assert_eq!(
        file.get_string(&["SidePanel"], "Module").as_deref(),
        Some("queue")
    );
    assert_eq!(file.get_bool(&["SidePanel"], "QueueClockTimes"), Some(true));
    assert_eq!(file.get_bool(&["General"], "CloseToTray"), Some(true));
    assert_eq!(
        file.get_bool(&["Playback"], "NotifyOnSongChange"),
        Some(false)
    );
    assert_eq!(
        file.get_string(&["Sort"], "albumsField").as_deref(),
        Some("name")
    );
    assert_eq!(file.get_i32(&["MiniPlayer"], "Width"), Some(320));
    assert_eq!(file.get_i32(&["ColumnWidths"], "Title"), Some(240));
    assert_eq!(
        file.get_string(&["Offline"], "StorageDirectory").as_deref(),
        Some("/data/music cache")
    );
    assert_eq!(file.get_bool(&["Offline"], "ManualOffline"), Some(true));
    assert_eq!(file.get_f64(&["Equalizer"], "Preamp"), Some(-3.5));
    assert_eq!(
        file.get_string_list(&["Equalizer"], "Gains"),
        Some(gains("1.50", "-2.25"))
    );
    assert_eq!(
        file.get_string(&["Equalizer", "Preset1"], "Name")
            .as_deref(),
        Some("Names = with [odd] characters")
    );
    assert_eq!(file.get_f64(&["Equalizer", "Preset0"], "Preamp"), Some(0.1));
    assert_eq!(
        file.get_string(&["ReplayGain"], "Mode").as_deref(),
        Some("track")
    );
    assert_eq!(file.get_f64(&["ReplayGain"], "Fallback"), Some(-0.1));
    assert_eq!(
        file.get_bool(&["ReplayGain"], "PreventClipping"),
        Some(false)
    );
    assert_eq!(file.get_bool(&["Scrobbling"], "PrivateMode"), Some(true));
    assert_eq!(file.get_bool(&["Lyrics"], "LookupOnLrclib"), Some(true));
    assert_eq!(file.get_i32(&["Streaming"], "MaxBitRate"), Some(128));
    assert_eq!(file.get_i32(&["Audio"], "CrossfadeSeconds"), Some(3));
    assert_eq!(file.get_bool(&["Queue"], "Restore"), Some(false));
    assert_eq!(file.get_i32(&["Queue"], "WriteInterval"), Some(30));
    assert_eq!(
        file.get_string(&["Shortcuts"], "playPause").as_deref(),
        Some("Ctrl+Space")
    );
    assert_eq!(
        file.get_string(&["Escapes"], "lead").as_deref(),
        Some(" a ")
    );
    assert_eq!(
        file.get_string_list(&["Escapes"], "list"),
        Some(vec!["a,b".to_owned(), "c\\d".to_owned(), String::new()])
    );
    assert_eq!(file.get_f64(&["Escapes"], "odd"), Some(0.1 + 0.2));
    assert!(file.has_key(&["Escapes"], " k "));
    assert!(file.has_key(&["Escapes"], "[k]"));
}

#[test]
fn the_kconfig_escape_lines_are_the_lines_of_the_rust_writer() {
    // The lines of the group [Escapes] that KConfig wrote must be the lines that the Rust writer writes.
    let section: Vec<&str> = KCONFIG_WRITTEN
        .split("\n\n")
        .find(|block| block.starts_with("[Escapes]"))
        .expect("the golden file has the group [Escapes]")
        .lines()
        .skip(1)
        .collect();
    assert_eq!(section.len(), 10);
    for line in section {
        assert!(
            RUST_WRITTEN.lines().any(|written| written == line),
            "{line}"
        );
    }
}

#[test]
fn the_kconfig_file_keeps_every_byte_when_it_is_not_changed() {
    assert_eq!(
        SettingsFile::parse(KCONFIG_WRITTEN).to_text(),
        KCONFIG_WRITTEN
    );
}
