// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_queuecode.cpp`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::read::ZlibDecoder;
use flutterplay_queue::queuecode::pack_payload;
use flutterplay_queue::{QueueCode, QueueCodeError};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::io::Read;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let unique = getrandom::u64().expect("the system random source is not available");
        let path = std::env::temp_dir().join(format!("flutterplay_queue_test_{unique}"));
        fs::create_dir_all(&path).expect("create temp directory");
        Self { path }
    }

    fn file_path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write_file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.file_path(name);
        let mut f = fs::File::create(&p).expect("create test file");
        f.write_all(bytes).expect("write test file");
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_ids(count: usize) -> Vec<String> {
    (0..count)
        .map(|i| {
            // 22 characters, like the ids of Navidrome.
            format!("{:x>22}", to_base36((i as u64) * 7919 + 1))
        })
        .collect()
}

fn to_base36(mut value: u64) -> String {
    if value == 0 {
        return String::from("0");
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = Vec::new();
    while value > 0 {
        buf.push(digits[(value % 36) as usize]);
        value /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).expect("ascii digits")
}

fn code_of_data(data: &[u8], version: u32) -> String {
    format!(
        "flutterplay-queue:{version}:{}",
        URL_SAFE_NO_PAD.encode(data)
    )
}

fn data_of_payload(payload: &[u8]) -> Vec<u8> {
    pack_payload(payload).expect("pack payload")
}

#[test]
fn crc_has_the_known_value() {
    assert_eq!(QueueCode::crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(QueueCode::crc32(b""), 0);
}

#[test]
fn round_trip() {
    let cases = [
        vec![String::from("abc123")],
        make_ids(5),
        make_ids(QueueCode::MAX_SONGS),
        vec![String::from("a"), String::from("b"), String::from("a")],
        vec![
            String::from("-"),
            String::from("_"),
            String::from("0"),
            String::from("-_-A9z"),
            "Q".repeat(QueueCode::MAX_ID_LENGTH),
        ],
    ];
    for ids in cases {
        let code = QueueCode::encode(&ids).expect("encode succeeds");
        assert!(code.starts_with("flutterplay-queue:1:"));
        assert!(!code.contains('='));
        assert!(!code.contains('+'));
        assert!(!code.contains('/'));
        let decoded = QueueCode::decode(&code).expect("decode succeeds");
        assert_eq!(decoded.ids, ids);
    }
}

#[test]
fn the_code_is_stable() {
    let ids = vec![String::from("a"), String::from("b")];
    let first = QueueCode::encode(&ids).expect("encode first");
    let second = QueueCode::encode(&ids).expect("encode second");
    assert_eq!(first, second);
    let decoded = QueueCode::decode(&first).expect("decode stable code");
    assert_eq!(decoded.ids, ids);
}

#[test]
fn the_code_holds_nothing_but_the_ids() {
    let code = QueueCode::encode(&["song-one"]).expect("encode song-one");
    let encoded_part = code.split(':').nth(2).expect("base64 section");
    let data = URL_SAFE_NO_PAD
        .decode(encoded_part)
        .expect("decode base64 section");
    let compressed = &data[4..];
    let payload_size =
        u32::from_be_bytes([compressed[0], compressed[1], compressed[2], compressed[3]]);
    assert_eq!(payload_size, 8);
    let mut decoder = ZlibDecoder::new(&compressed[4..]);
    let mut payload = Vec::new();
    decoder.read_to_end(&mut payload).expect("decompress");
    assert_eq!(payload, b"song-one");
}

#[test]
fn encode_refuses() {
    let cases: Vec<(Vec<String>, QueueCodeError)> = vec![
        (Vec::new(), QueueCodeError::NoSongs),
        (make_ids(QueueCode::MAX_SONGS + 1), QueueCodeError::TooLarge),
        (vec![String::new()], QueueCodeError::InvalidId),
        (vec![String::from("a b")], QueueCodeError::InvalidId),
        (vec![String::from("a\nb")], QueueCodeError::InvalidId),
        (vec![String::from("café")], QueueCodeError::InvalidId),
        (
            vec!["a".repeat(QueueCode::MAX_ID_LENGTH + 1)],
            QueueCodeError::InvalidId,
        ),
    ];
    for (ids, expected) in cases {
        assert_eq!(QueueCode::encode(&ids), Err(expected));
    }
}

#[test]
fn safe_ids() {
    let long_id = "a".repeat(128);
    let too_long_id = "a".repeat(QueueCode::MAX_ID_LENGTH + 1);
    let cases = [
        ("Abc09", true),
        ("a-b_c", true),
        ("tr:12345", true),
        ("song.123", true),
        ("user@server", true),
        (long_id.as_str(), true),
        (too_long_id.as_str(), false),
        ("a/b", false),
        ("..", false),
        ("a&b=c", false),
        ("%2e", false),
        ("a?b", false),
        ("\0", false),
        ("", false),
    ];
    for (id, safe) in cases {
        assert_eq!(QueueCode::is_safe_id(id), safe, "id = {id:?}");
    }
}

#[test]
fn decode_accepts_damage_from_chats() {
    let cases = [
        ("", "", 0),
        ("  \n\t", " \r\n ", 0),
        ("\"", "\"", 0),
        ("“", "”", 0),
        ("'", "'", 0),
        ("`", "`", 0),
        ("<", ">", 0),
        ("", "", 40),
        (" \"", "\" ", 17),
    ];
    let ids = make_ids(30);
    let base_code = QueueCode::encode(&ids).expect("encode ids");
    for (prefix, suffix, break_every) in cases {
        let mut code = base_code.clone();
        if break_every > 0 {
            let mut broken = String::new();
            for (i, ch) in code.chars().enumerate() {
                broken.push(ch);
                if (i + 1) % break_every == 0 {
                    broken.push_str("\r\n");
                }
            }
            code = broken;
        }
        let decoded =
            QueueCode::decode(&format!("{prefix}{code}{suffix}")).expect("decode damaged");
        assert_eq!(decoded.ids, ids);
    }
}

#[test]
fn not_a_code() {
    let cases = [
        "",
        "  \n ",
        "hello world",
        "flutterplay-join:1:abcd",
        "flutterplay-queue:abcd",
        "flutterplay-queue:x:abcd",
        "flutterplay-queue:0:abcd",
        "flutterplay-queue:-1:abcd",
        "flutterplay-queue:99999999999999999999:abcd",
    ];
    for text in cases {
        assert_eq!(QueueCode::decode(text), Err(QueueCodeError::NotACode));
    }
}

#[test]
fn a_newer_version_is_named() {
    let code = QueueCode::encode(&["a"]).expect("encode a");
    let newer = code.replacen("flutterplay-queue:1:", "flutterplay-queue:2:", 1);
    assert_eq!(QueueCode::decode(&newer), Err(QueueCodeError::NewerVersion));
    // The data of a newer version is not read at all.
    assert_eq!(
        QueueCode::decode("flutterplay-queue:7:!!!!"),
        Err(QueueCodeError::NewerVersion)
    );
    assert_eq!(
        QueueCode::decode("flutterplay-queue:999999999:"),
        Err(QueueCodeError::NewerVersion)
    );
}

#[test]
fn the_checksum_finds_damage() {
    let expected_ids = make_ids(20);
    let code = QueueCode::encode(&expected_ids).expect("encode 20 ids");
    let start = code[15..].find(':').expect("second colon") + 15 + 1;
    let bytes = code.as_bytes();
    let mut detected = 0usize;
    for i in start..bytes.len() {
        let mut damaged = bytes.to_vec();
        damaged[i] = if bytes[i] == b'A' { b'B' } else { b'A' };
        let damaged_str = std::str::from_utf8(&damaged).expect("ascii");
        match QueueCode::decode(damaged_str) {
            Ok(decoded) => assert_eq!(decoded.ids, expected_ids, "a damaged code gave other songs"),
            Err(err) => {
                detected += 1;
                assert!(err == QueueCodeError::Damaged || err == QueueCodeError::InvalidId);
            }
        }
    }
    assert!(detected >= bytes.len() - start - 4);
}

#[test]
fn a_cut_code_is_damaged() {
    let code = QueueCode::encode(&make_ids(20)).expect("encode 20 ids");
    for length in 0..code.len() {
        let result = QueueCode::decode(&code[..length]);
        assert!(result.is_err(), "length = {length}");
        if length > 17 {
            assert_eq!(result, Err(QueueCodeError::Damaged));
        }
    }
}

#[test]
fn bad_characters_are_damage() {
    assert_eq!(
        QueueCode::decode("flutterplay-queue:1:ab$cd"),
        Err(QueueCodeError::Damaged)
    );
    assert_eq!(
        QueueCode::decode("flutterplay-queue:1:"),
        Err(QueueCodeError::Damaged)
    );
    assert_eq!(
        QueueCode::decode("flutterplay-queue:1:ab=="),
        Err(QueueCodeError::Damaged)
    );
}

#[test]
fn a_code_without_songs_is_named() {
    assert_eq!(
        QueueCode::decode(&code_of_data(&data_of_payload(b""), 1)),
        Err(QueueCodeError::NoSongs)
    );
}

#[test]
fn a_code_with_a_bad_id_is_named() {
    let long_bad = vec![b'a'; QueueCode::MAX_ID_LENGTH + 1];
    let cases: [&[u8]; 6] = [
        b"a\nb/c",
        b"a\n\nb",
        b"a\nb\n",
        b"a&u=admin",
        b"a\xff\xfe",
        &long_bad,
    ];
    for payload in cases {
        assert_eq!(
            QueueCode::decode(&code_of_data(&data_of_payload(payload), 1)),
            Err(QueueCodeError::InvalidId)
        );
    }
}

#[test]
fn too_many_songs_are_refused() {
    let mut payload = Vec::new();
    for i in 0..=QueueCode::MAX_SONGS {
        if i > 0 {
            payload.push(b'\n');
        }
        payload.push(b'a');
    }
    assert_eq!(
        QueueCode::decode(&code_of_data(&data_of_payload(&payload), 1)),
        Err(QueueCodeError::TooLarge)
    );
    // Exactly the limit works.
    payload.truncate(payload.len() - 2);
    let decoded = QueueCode::decode(&code_of_data(&data_of_payload(&payload), 1))
        .expect("exact limit succeeds");
    assert_eq!(decoded.ids.len(), QueueCode::MAX_SONGS);
}

#[test]
fn a_large_payload_is_refused_before_it_is_unpacked() {
    // The data says that it has 1 GiB after unpacking. The decoder shall refuse it without a large allocation.
    let mut data = vec![0u8; 4];
    let mut compressed = pack_payload(b"abc").expect("pack abc");
    // Remove the 4-byte checksum that pack_payload adds. Then corrupt the uncompressed size byte.
    let mut qcompressed = compressed.split_off(4);
    qcompressed[0] = 0x40;
    data.extend_from_slice(&qcompressed);
    assert_eq!(
        QueueCode::decode(&code_of_data(&data, 1)),
        Err(QueueCodeError::Damaged)
    );

    // A payload of 2 MiB of one letter packs to a small code. The decoder refuses it.
    let big = vec![b'a'; 2 * 1024 * 1024];
    let timer = Instant::now();
    assert_eq!(
        QueueCode::decode(&code_of_data(&data_of_payload(&big), 1)),
        Err(QueueCodeError::Damaged)
    );
    assert!(timer.elapsed().as_millis() < 2000);
}

#[test]
fn a_large_text_is_refused() {
    let three_mib = format!("flutterplay-queue:1:{}", "A".repeat(3 * 1024 * 1024));
    assert_eq!(QueueCode::decode(&three_mib), Err(QueueCodeError::TooLarge));
    let two_max_data = format!(
        "flutterplay-queue:1:{}",
        "A".repeat(QueueCode::MAX_DATA_BYTES * 2)
    );
    assert_eq!(
        QueueCode::decode(&two_max_data),
        Err(QueueCodeError::TooLarge)
    );
    // A text with white space only is not a code. The decoder refuses it fast.
    let spaces = " ".repeat(5 * 1024 * 1024);
    assert_eq!(QueueCode::decode(&spaces), Err(QueueCodeError::TooLarge));
}

#[test]
fn random_input_never_crashes() {
    let mut rng = StdRng::seed_from_u64(12345);
    let timer = Instant::now();
    let good = QueueCode::encode(&make_ids(50)).expect("encode 50 ids");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for round in 0..3000 {
        let text = match round % 4 {
            0 => {
                // Random bytes decoded as Latin-1 characters.
                let len = rng.random_range(1..400);
                (0..len)
                    .map(|_| char::from(rng.random::<u8>()))
                    .collect::<String>()
            }
            1 => {
                // A valid prefix with a random base64url tail.
                let len = rng.random_range(0..300);
                let rest: String = (0..len)
                    .map(|_| char::from(alphabet[rng.random_range(0..64)]))
                    .collect();
                format!("flutterplay-queue:1:{rest}")
            }
            2 => {
                // A valid code with random character changes.
                let mut bytes = good.as_bytes().to_vec();
                let changes = 1 + rng.random_range(0..4);
                for _ in 0..changes {
                    let idx = rng.random_range(0..bytes.len());
                    bytes[idx] = rng.random_range(32..127);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            }
            _ => {
                // A valid code with a random slice removed.
                let mut chars: Vec<char> = good.chars().collect();
                let pos = rng.random_range(0..chars.len());
                let count = rng.random_range(1..40).min(chars.len() - pos);
                chars.drain(pos..pos + count);
                chars.into_iter().collect()
            }
        };
        if let Ok(decoded) = QueueCode::decode(&text) {
            assert!(!decoded.ids.is_empty());
            for id in &decoded.ids {
                assert!(QueueCode::is_safe_id(id));
            }
        }
    }
    assert!(timer.elapsed().as_millis() < 20000);
}

#[test]
fn random_compressed_data_never_crashes() {
    let mut rng = StdRng::seed_from_u64(777);
    for round in 0..1500 {
        let len = rng.random_range(0..200);
        let mut data: Vec<u8> = (0..len).map(|_| rng.random::<u8>()).collect();
        if round % 2 == 0 && data.len() > 8 {
            data[4] = 0;
            data[5] = 0;
            data[6] = 0;
            data[7] = rng.random_range(1..100);
        }
        assert!(QueueCode::decode(&code_of_data(&data, 1)).is_err());
    }
}

#[test]
fn file_round_trip() {
    let dir = TempDir::new();
    let path = dir.file_path("queue.flutterplay-queue");
    let ids = make_ids(200);
    let code = QueueCode::encode(&ids).expect("encode 200 ids");
    assert!(QueueCode::write_file(&path, &code).is_ok());

    let bytes = fs::read(&path).expect("read written file");
    assert_eq!(bytes.iter().filter(|&&b| b == b'\n').count(), 1);
    assert!(bytes.ends_with(b"\n"));
    assert_eq!(
        std::str::from_utf8(&bytes).expect("utf8").trim(),
        code.as_str()
    );
    assert_eq!(QueueCode::decode_file(&path).expect("decode file").ids, ids);
}

#[test]
fn file_problems() {
    let dir = TempDir::new();
    assert_eq!(
        QueueCode::decode_file(&dir.file_path("missing")),
        Err(QueueCodeError::Unreadable)
    );
    assert_eq!(
        QueueCode::decode_file(&dir.path),
        Err(QueueCodeError::Unreadable)
    );
    assert_eq!(
        QueueCode::write_file(&dir.file_path("no/such/dir/file"), "x"),
        Err(QueueCodeError::Unreadable)
    );

    assert_eq!(
        QueueCode::decode_file(&dir.write_file("text", b"not a code")),
        Err(QueueCodeError::NotACode)
    );
    assert_eq!(
        QueueCode::decode_file(&dir.write_file("empty", b"")),
        Err(QueueCodeError::NotACode)
    );
    assert_eq!(
        QueueCode::decode_file(
            &dir.write_file("large", &vec![b'a'; QueueCode::MAX_FILE_BYTES + 1])
        ),
        Err(QueueCodeError::TooLarge)
    );
    // Exactly the limit is read. The text is still not a code.
    assert_eq!(
        QueueCode::decode_file(&dir.write_file("limit", &vec![b'a'; QueueCode::MAX_FILE_BYTES])),
        Err(QueueCodeError::NotACode)
    );
    // The file may have a byte order mark and Windows line breaks.
    let code = QueueCode::encode(&make_ids(3)).expect("encode 3 ids");
    let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
    bom_bytes.extend_from_slice(code.as_bytes());
    bom_bytes.extend_from_slice(b"\r\n");
    assert_eq!(
        QueueCode::decode_file(&dir.write_file("bom", &bom_bytes))
            .expect("decode bom")
            .ids,
        make_ids(3)
    );
}

#[test]
fn playlist_code_round_trip_and_normalization() {
    let ids = vec![String::from("s0-0-0"), String::from("s0-0-1")];
    let code = QueueCode::encode_playlist("  My\r\nFavourites  ", &ids).expect("encode playlist");
    assert!(code.starts_with("flutterplay-playlist:1:"));

    let mixed_case = format!(" \n {}{} \n", code[..18].to_uppercase(), &code[18..]);
    let decoded = QueueCode::decode(&mixed_case).expect("decode playlist");
    assert_eq!(decoded.name, "My  Favourites");
    assert_eq!(decoded.ids, ids);

    let empty_name_code =
        QueueCode::encode_playlist(" \r\n\t ", &ids).expect("encode empty name playlist");
    let empty_name_decoded = QueueCode::decode(&empty_name_code).expect("decode empty name");
    assert_eq!(empty_name_decoded.name, "Playlist");

    let long_name = "Z".repeat(QueueCode::MAX_NAME_LENGTH + 50);
    let long_name_decoded =
        QueueCode::decode(&QueueCode::encode_playlist(&long_name, &ids).expect("encode long name"))
            .expect("decode long name");
    assert_eq!(long_name_decoded.name.len(), QueueCode::MAX_NAME_LENGTH);
}

#[test]
fn playlist_code_rejects_bad_payloads() {
    let playlist_code_of_payload = |payload: &[u8]| {
        format!(
            "flutterplay-playlist:1:{}",
            URL_SAFE_NO_PAD.encode(data_of_payload(payload))
        )
    };
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(b"")),
        Err(QueueCodeError::NoSongs)
    );
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(b"OnlyName")),
        Err(QueueCodeError::NoSongs)
    );
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(b"\ns1")),
        Err(QueueCodeError::Damaged)
    );
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(b"Bad\x07Name\ns1")),
        Err(QueueCodeError::Damaged)
    );
    let mut long_name_payload = vec![b'A'; QueueCode::MAX_NAME_LENGTH + 1];
    long_name_payload.extend_from_slice(b"\ns1");
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(&long_name_payload)),
        Err(QueueCodeError::Damaged)
    );
    assert_eq!(
        QueueCode::decode(&playlist_code_of_payload(b"Name\nbad/id")),
        Err(QueueCodeError::InvalidId)
    );
}

#[test]
fn helper_path_type_check() {
    let p = Path::new("/nonexistent/path/for/check");
    assert_eq!(QueueCode::decode_file(p), Err(QueueCodeError::Unreadable));
}
