use flutterplay_settings::SettingsFile;

const KCONFIG: &str = include_str!("golden/kconfig_written.ini");
const HAND: &str = include_str!("golden/hand_edited.ini");

#[test]
fn a_file_that_is_not_changed_keeps_every_byte() {
    for text in [KCONFIG, HAND, "", "A=1", "A=1\n\n\n", "\n"] {
        assert_eq!(SettingsFile::parse(text).to_text(), text);
    }
}

#[test]
fn the_kconfig_file_gives_the_typed_values() {
    let file = SettingsFile::parse(KCONFIG);
    assert_eq!(file.get_i32(&["Audio"], "CrossfadeSeconds"), Some(3));
    assert_eq!(file.get_bool(&["General"], "CloseToTray"), Some(true));
    assert_eq!(file.get_f64(&["Playback"], "Speed"), Some(1.25));
    assert_eq!(file.get_f64(&["Equalizer"], "Preamp"), Some(-1.5));
    assert_eq!(
        file.get_string(&["Offline"], "StorageDirectory").as_deref(),
        Some("/data/music files")
    );
    assert_eq!(
        file.get_string(&["Visualiser"], "CustomColour").as_deref(),
        Some("#3daee9")
    );
    let gains = file.get_string_list(&["Equalizer"], "Gains").unwrap();
    assert_eq!(gains.len(), 10);
    assert_eq!(gains[2], "-2.25");
}

#[test]
fn the_nested_groups_have_their_own_values_and_names() {
    let file = SettingsFile::parse(KCONFIG);
    assert_eq!(file.group_names(&["Equalizer"]), ["Preset0", "Preset1"]);
    assert_eq!(
        file.group_names(&[]),
        [
            "Audio",
            "ColumnWidths",
            "Equalizer",
            "General",
            "Offline",
            "Playback",
            "Shortcuts",
            "SidePanel",
            "Sort",
            "Visualiser"
        ]
    );
    assert_eq!(
        file.get_string(&["Equalizer", "Preset0"], "Name")
            .as_deref(),
        Some("Flat ")
    );
    assert_eq!(
        file.get_string(&["Equalizer", "Preset1"], "Name")
            .as_deref(),
        Some("Bass\\, boost\\\\x")
    );
    assert!(file.has_group(&["Equalizer", "Preset1"]));
    assert!(!file.has_group(&["Preset1"]));
}

#[test]
fn a_hand_edited_file_is_read_like_kconfig_reads_it() {
    let file = SettingsFile::parse(HAND);
    assert_eq!(file.get_string(&[], "Orphan").as_deref(), Some("top level"));
    assert_eq!(file.get_i32(&["Playback"], "Volume"), Some(55));
    assert_eq!(
        file.get_string(&["Playback"], "UnknownKey").as_deref(),
        Some("keep\nme")
    );
    assert_eq!(file.get_bool(&["Playback"], "Flag"), Some(true));
    assert_eq!(file.get_bool(&["Playback"], "Off"), Some(false));
    assert_eq!(file.get_i32(&["Playback"], "Bad"), None);
    assert_eq!(file.get_bool(&["Playback"], "Bad"), None);
    assert_eq!(file.get_bool(&["Playback"], "Shuffle"), Some(false));
    assert_eq!(file.get_i32(&["Playback"], "Locked"), Some(1));
    assert_eq!(
        file.get_string(&["Weird[Name"], "Key=Name").as_deref(),
        Some("a\tbA")
    );
}

#[test]
fn a_change_writes_the_file_like_kconfig_does() {
    // KConfig writes the whole file after a change: no comment, no blank line inside a group,
    // one blank line before each group, and no group without keys.
    let mut file = SettingsFile::parse(HAND);
    file.set_i32(&["Playback"], "Volume", 60);
    assert_eq!(
        file.to_text(),
        "Orphan=top level\n\n[Playback]\nVolume=60\nSpeed=1.5\nUnknownKey=keep\\nme\nSpeed[$i]=2\nFlag=YES\nOff=0\nBad=abc\n\n[Playback]\nShuffle=false\n\n[Weird\\x5bName]\nKey\\x3dName=a\\tb\\x41\n\n[Playback][$i]\nLocked=1\n"
    );
}

#[test]
fn a_change_of_a_comment_free_file_keeps_its_other_lines() {
    let mut file = SettingsFile::parse("[A]\nx=1\ny=2\n");
    file.set_i32(&["A"], "x", 5);
    assert_eq!(file.to_text(), "[A]\nx=5\ny=2\n");
}

#[test]
fn a_file_with_comments_and_no_change_keeps_them() {
    let text = "# top\n\n[A]\n; note\nk = same\n";
    let mut file = SettingsFile::parse(text);
    file.set_string(&["A"], "k", "same");
    file.delete_key(&["A"], "missing");
    assert_eq!(file.to_text(), text);
}

#[test]
fn a_group_without_keys_is_not_written_after_a_change() {
    let mut file = SettingsFile::parse("[A]\nx=1\n\n[B]\ny=2\n");
    file.delete_key(&["B"], "y");
    file.set_i32(&["C"], "z", 3);
    assert_eq!(file.to_text(), "[A]\nx=1\n\n[C]\nz=3\n");
}

#[test]
fn keys_and_values_are_trimmed_of_ascii_white_space_only() {
    let file = SettingsFile::parse("[A]\nv=val\t\nw=\u{b}val\r\nn=val\u{a0}\nk \t=x\n");
    assert_eq!(file.get_string(&["A"], "v").as_deref(), Some("val"));
    assert_eq!(file.get_string(&["A"], "w").as_deref(), Some("val"));
    assert_eq!(file.get_string(&["A"], "n").as_deref(), Some("val\u{a0}"));
    assert_eq!(file.get_string(&["A"], "k").as_deref(), Some("x"));
}

#[test]
fn a_value_that_does_not_change_keeps_its_line() {
    let mut file = SettingsFile::parse(HAND);
    file.set_i32(&["Playback"], "Volume", 55);
    assert_eq!(file.to_text(), HAND);
}

#[test]
fn a_new_key_goes_to_the_end_of_its_group_and_anew_group_to_the_end_of_the_file() {
    let mut file = SettingsFile::parse("[A]\nx=1\n\n[B]\ny=2\n");
    file.set_bool(&["A"], "z", true);
    file.set_string(&["C", "D"], "k", " v ");
    assert_eq!(
        file.to_text(),
        "[A]\nx=1\nz=true\n\n[B]\ny=2\n\n[C][D]\nk=\\sv\\s\n"
    );
}

#[test]
fn the_top_level_key_goes_before_the_first_group() {
    let mut file = SettingsFile::parse("[A]\nx=1\n");
    file.set_i32(&[], "top", 1);
    assert_eq!(file.to_text(), "top=1\n\n[A]\nx=1\n");
}

#[test]
fn delete_key_and_delete_group_keep_the_rest() {
    let mut file = SettingsFile::parse(KCONFIG);
    file.delete_key(&["Playback"], "Speed");
    assert!(!file.has_key(&["Playback"], "Speed"));
    assert!(file.has_key(&["Playback"], "Volume"));
    file.delete_group(&["Equalizer"]);
    assert!(!file.has_group(&["Equalizer"]));
    assert!(!file.has_group(&["Equalizer", "Preset0"]));
    assert!(file.has_group(&["General"]));
    assert!(file.to_text().contains("[General]\nCloseToTray=true\n"));
}

#[test]
fn a_preset_list_rewrite_leaves_the_other_groups() {
    let mut file = SettingsFile::parse(KCONFIG);
    for name in file.group_names(&["Equalizer"]) {
        file.delete_group(&["Equalizer", &name]);
    }
    file.set_string(&["Equalizer", "Preset0"], "Name", "One");
    let text = file.to_text();
    assert!(text.contains("[Equalizer][Preset0]\nName=One\n"));
    assert!(!text.contains("Preset1"));
    assert!(text.contains("[Audio]\nCrossfadeSeconds=3\n"));
}

#[test]
fn the_last_value_of_adoubled_key_wins() {
    let file = SettingsFile::parse("[A]\nx=1\nx=2\n[A]\nx=3\n");
    assert_eq!(file.get_i32(&["A"], "x"), Some(3));
}

#[test]
fn write_and_read_use_the_path_of_the_caller() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("sub").join("flutterplaytestrc");
    assert_eq!(SettingsFile::read(&path).unwrap(), SettingsFile::new());
    let mut file = SettingsFile::new();
    file.set_i32(&["Playback"], "Volume", 70);
    file.write(&path).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[Playback]\nVolume=70\n"
    );
    let mut again = SettingsFile::read(&path).unwrap();
    again.set_i32(&["Playback"], "Volume", 71);
    again.write(&path).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[Playback]\nVolume=71\n"
    );
    let names: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn doubles_are_written_like_kconfig_writes_them() {
    // The table is the output of KConfig 6.32 (writeEntry of a double). KConfig uses the shortest digits.
    let mut file = SettingsFile::new();
    for (value, text) in [
        (1.0, "1"),
        (10.0, "10"),
        (10000.0, "10000"),
        (1e5, "1e+05"),
        (1.25, "1.25"),
        (-1.5, "-1.5"),
        (0.1, "0.1"),
        (0.0, "0"),
        (-0.0, "0"),
        (1.0 / 3.0, "0.3333333333333333"),
        (100.0, "100"),
        (1e-5, "1e-05"),
        (1e-4, "1e-04"),
        (0.001, "0.001"),
        (0.000125, "0.000125"),
        (1.5e20, "1.5e+20"),
        (1e12, "1e+12"),
        (1.5e10, "1.5e+10"),
        (1234567.5, "1234567.5"),
        (-1234567.5, "-1234567.5"),
        (99999999999.5, "99999999999.5"),
        (1234567890123.5, "1234567890123.5"),
        (123456789012345678.0, "123456789012345680"),
        (0.30000000000000004, "0.30000000000000004"),
        (2.5e-3, "0.0025"),
        (5e-324, "5e-324"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        file.set_f64(&["G"], "k", value);
        assert_eq!(
            file.get_string(&["G"], "k").as_deref(),
            Some(text),
            "{value}"
        );
    }
}

#[test]
fn strings_with_special_characters_round_trip() {
    let mut file = SettingsFile::new();
    for value in [
        "",
        " ",
        "  a  ",
        "a\\b",
        "line\nbreak\ttab\rcr",
        "\u{1}ctl",
        "uni\u{e9}\u{4e16}",
        "a=b[c]",
        "x,y",
    ] {
        file.set_string(&["G"], "k", value);
        let reread = SettingsFile::parse(&file.to_text());
        assert_eq!(
            reread.get_string(&["G"], "k").as_deref(),
            Some(value),
            "{value:?}"
        );
    }
}

#[test]
fn string_lists_keep_commas_backslashes_and_the_empty_cases() {
    let mut file = SettingsFile::new();
    let lists: [Vec<&str>; 6] = [
        vec![],
        vec![""],
        vec!["a", "b"],
        vec!["a,b", "c\\d"],
        vec!["", ""],
        vec![" x", "y "],
    ];
    for list in lists {
        let items: Vec<String> = list.iter().map(|item| (*item).to_owned()).collect();
        file.set_string_list(&["G"], "k", &items);
        let reread = SettingsFile::parse(&file.to_text());
        assert_eq!(reread.get_string_list(&["G"], "k"), Some(items), "{list:?}");
    }
    file.set_string_list(&["G"], "k", &["a,b".to_owned(), "c".to_owned()]);
    assert_eq!(file.to_text(), "[G]\nk=a\\\\,b,c\n");
}

#[test]
fn keys_and_group_names_with_syntax_characters_are_escaped() {
    // The escapes are the ones of KConfig 6.32 (see the keys of the cross test).
    let mut file = SettingsFile::new();
    file.set_i32(&["a]b", "c"], "k=1", 7);
    assert_eq!(file.to_text(), "[a\\x5db][c]\nk\\x3d1=7\n");
    let reread = SettingsFile::parse(&file.to_text());
    assert_eq!(reread.get_i32(&["a]b", "c"], "k=1"), Some(7));

    let mut file = SettingsFile::new();
    file.set_i32(&["Eq/Odd", "P=1"], " lead", 1);
    file.set_i32(&["Eq/Odd", "P=1"], "trail ", 2);
    file.set_i32(&["Eq/Odd", "P=1"], "tab\tkey", 3);
    file.set_i32(&["Eq/Odd", "P=1"], "back\\slash", 4);
    assert_eq!(
        file.to_text(),
        "[Eq/Odd][P=1]\n\\slead=1\ntrail\\s=2\ntab\\tkey=3\nback\\\\slash=4\n"
    );
    let reread = SettingsFile::parse(&file.to_text());
    assert_eq!(reread.get_i32(&["Eq/Odd", "P=1"], " lead"), Some(1));
    assert_eq!(reread.get_i32(&["Eq/Odd", "P=1"], "back\\slash"), Some(4));
}

#[test]
fn group_names_keep_spaces_and_escape_brackets_only() {
    let mut file = SettingsFile::new();
    file.set_i32(&[" lead", "x]y", "a[b"], "k", 5);
    file.set_i32(&["k=v", "t\\tab"], "k", 6);
    assert_eq!(
        file.to_text(),
        "[ lead][x\\x5dy][a\\x5bb]\nk=5\n\n[k=v][t\\\\tab]\nk=6\n"
    );
}

#[test]
fn a_key_that_akconfig_file_writes_for_the_app_is_found() {
    let file = SettingsFile::parse(KCONFIG);
    for (group, key) in [
        (vec!["Shortcuts"], "playPause"),
        (vec!["Sort"], "albumsField"),
    ] {
        assert!(file.has_key(&group, key));
    }
    assert!(!file.has_key(&["Shortcuts"], "next"));
}
