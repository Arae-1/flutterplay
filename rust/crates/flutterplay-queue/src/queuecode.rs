// SPDX-License-Identifier: GPL-3.0-or-later
//! Queue code encoder and decoder (`queuecode.*` of the C++ code).
//!
//! Text form: `"flutterplay-queue:" + version + ":" + base64url(no padding)` (or `"flutterplay-playlist:"`).
//! Data: 4 bytes of CRC-32 (big endian) of the payload. Then 4 bytes of uncompressed size (big endian).
//! Then the zlib stream.
//! Payload: song ids as UTF-8 text. Each id is on its own line. The ids are separated by `"\n"`.
//!
//! All input is untrusted. The decoder checks every limit before it allocates memory.

use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

const QUEUE_PREFIX: &str = "flutterplay-queue:";
const PLAYLIST_PREFIX: &str = "flutterplay-playlist:";
const CHECKSUM_BYTES: usize = 4;
const QUOTES: &str = "\"'`<>«»‘’‚‛“”„‟‹›";

/// The reason why encoding or decoding a queue code failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueCodeError {
    /// The text is not a queue code.
    NotACode,
    /// The code has a format version that this application does not know.
    NewerVersion,
    /// The data cannot be read, or the checksum is wrong.
    Damaged,
    /// The code, the data, or the number of songs is above a limit.
    TooLarge,
    /// The code holds no song.
    NoSongs,
    /// The code holds an id with characters that are not allowed.
    InvalidId,
    /// A file cannot be read or written.
    Unreadable,
}

/// Result of decoding a queue code or playlist code.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DecodedQueueCode {
    /// Playlist name. Empty for a plain queue code.
    pub name: String,
    /// Song ids in queue order.
    pub ids: Vec<String>,
}

/// Queue code codec and limits.
pub struct QueueCode;

impl QueueCode {
    /// Current queue code format version.
    pub const VERSION: u32 = 1;
    /// Maximum number of songs in a queue code.
    pub const MAX_SONGS: usize = 5000;
    /// Maximum bytes of the decoded data and of the uncompressed payload.
    pub const MAX_DATA_BYTES: usize = 1024 * 1024;
    /// Maximum bytes of a file that the file decoder reads.
    pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
    /// Maximum length of one song id.
    pub const MAX_ID_LENGTH: usize = 512;
    /// Maximum length of a playlist name.
    pub const MAX_NAME_LENGTH: usize = 256;
    /// Maximum character count of code text after cleaning.
    const MAX_TEXT_CHARS: usize = Self::MAX_DATA_BYTES * 4 / 3 + 64;

    /// Compute the CRC-32 (the polynomial of zlib and PNG) of the bytes.
    pub fn crc32(bytes: &[u8]) -> u32 {
        static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            let mut tbl = [0u32; 256];
            for (i, slot) in tbl.iter_mut().enumerate() {
                let mut value = i as u32;
                for _ in 0..8 {
                    value = if (value & 1) != 0 {
                        0xEDB8_8320u32 ^ (value >> 1)
                    } else {
                        value >> 1
                    };
                }
                *slot = value;
            }
            tbl
        });

        let mut crc = 0xFFFF_FFFFu32;
        for &byte in bytes {
            crc = table[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
        }
        crc ^ 0xFFFF_FFFFu32
    }

    /// True when the id has 1 to `MAX_ID_LENGTH` non-whitespace printable ASCII bytes
    /// without query/path-separator characters (`/`, `\`, `?`, `&`, `=`, `#`, `%`) or `..`.
    pub fn is_safe_id(id: &str) -> bool {
        if id.is_empty() || id.len() > Self::MAX_ID_LENGTH || id.contains("..") {
            return false;
        }
        id.bytes().all(|b| {
            (0x21..=0x7E).contains(&b)
                && !matches!(b, b'/' | b'\\' | b'?' | b'&' | b'=' | b'#' | b'%')
        })
    }

    /// Make the code of a list of song ids.
    pub fn encode<S: AsRef<str>>(ids: &[S]) -> Result<String, QueueCodeError> {
        validate_ids(ids)?;
        let payload = join_ids(ids);
        let data = pack_payload(&payload)?;
        Ok(format!(
            "{QUEUE_PREFIX}{}:{}",
            Self::VERSION,
            URL_SAFE_NO_PAD.encode(&data)
        ))
    }

    /// Make the code of a playlist with its name and song ids.
    pub fn encode_playlist<S: AsRef<str>>(name: &str, ids: &[S]) -> Result<String, QueueCodeError> {
        validate_ids(ids)?;
        let normalized_name = normalize_playlist_name(name);
        let joined = join_ids(ids);
        let mut payload = Vec::with_capacity(normalized_name.len() + 1 + joined.len());
        payload.extend_from_slice(normalized_name.as_bytes());
        payload.push(b'\n');
        payload.extend_from_slice(&joined);
        let data = pack_payload(&payload)?;
        Ok(format!(
            "{PLAYLIST_PREFIX}{}:{}",
            Self::VERSION,
            URL_SAFE_NO_PAD.encode(&data)
        ))
    }

    /// Read a code. The text can have white space and quotes or brackets at the two ends.
    pub fn decode(text: &str) -> Result<DecodedQueueCode, QueueCodeError> {
        if text.len() > Self::MAX_TEXT_CHARS * 2
            && text.encode_utf16().count() > Self::MAX_TEXT_CHARS * 2
        {
            // Too long to be a code, even with white space in it. Do not clean it.
            return Err(QueueCodeError::TooLarge);
        }

        let code = cleaned(text, Self::MAX_TEXT_CHARS + 1);
        let bytes = code.as_bytes();
        let is_queue = bytes
            .get(..QUEUE_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(QUEUE_PREFIX.as_bytes()));
        let is_playlist = !is_queue
            && bytes
                .get(..PLAYLIST_PREFIX.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(PLAYLIST_PREFIX.as_bytes()));
        if !is_queue && !is_playlist {
            return Err(QueueCodeError::NotACode);
        }

        let prefix_len = if is_playlist {
            PLAYLIST_PREFIX.len()
        } else {
            QUEUE_PREFIX.len()
        };
        let rest = &code[prefix_len..];
        let Some(colon_offset) = rest.find(':') else {
            return Err(QueueCodeError::NotACode);
        };
        let version_text = &rest[..colon_offset];
        if version_text.is_empty()
            || version_text.len() > 9
            || !version_text.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(QueueCodeError::NotACode);
        }
        let version: u32 = version_text.parse().map_err(|_| QueueCodeError::NotACode)?;
        if version < 1 {
            return Err(QueueCodeError::NotACode);
        }
        if version > Self::VERSION {
            return Err(QueueCodeError::NewerVersion);
        }
        if code.encode_utf16().count() > Self::MAX_TEXT_CHARS {
            return Err(QueueCodeError::TooLarge);
        }

        let encoded = &rest[colon_offset + 1..];
        if encoded.is_empty() || !encoded.is_ascii() {
            return Err(QueueCodeError::Damaged);
        }
        let data = URL_SAFE_NO_PAD
            .decode(encoded.as_bytes())
            .map_err(|_| QueueCodeError::Damaged)?;
        if data.len() < CHECKSUM_BYTES + 4 {
            return Err(QueueCodeError::Damaged);
        }
        if data.len() > Self::MAX_DATA_BYTES {
            return Err(QueueCodeError::TooLarge);
        }

        let expected_crc = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
        let compressed = &data[CHECKSUM_BYTES..];
        let payload_size =
            u32::from_be_bytes([compressed[0], compressed[1], compressed[2], compressed[3]])
                as usize;
        if payload_size > Self::MAX_DATA_BYTES {
            return Err(QueueCodeError::Damaged);
        }

        let payload = decompress_payload(compressed, payload_size)?;
        if Self::crc32(&payload) != expected_crc {
            return Err(QueueCodeError::Damaged);
        }
        if payload.is_empty() {
            return Err(QueueCodeError::NoSongs);
        }

        // Count the lines before the list is allocated. Empty lines then use no memory.
        let max_newlines = if is_playlist {
            Self::MAX_SONGS
        } else {
            Self::MAX_SONGS - 1
        };
        let newline_count = payload.iter().filter(|&&b| b == b'\n').count();
        if newline_count > max_newlines {
            return Err(QueueCodeError::TooLarge);
        }

        let lines: Vec<&[u8]> = payload.split(|&b| b == b'\n').collect();
        let mut decoded = DecodedQueueCode::default();
        let start_line = if is_playlist {
            let name = String::from_utf8_lossy(lines[0]).into_owned();
            if name.is_empty()
                || name.encode_utf16().count() > Self::MAX_NAME_LENGTH
                || name.chars().any(|c| (c as u32) < 0x20)
            {
                return Err(QueueCodeError::Damaged);
            }
            if lines.len() < 2 {
                return Err(QueueCodeError::NoSongs);
            }
            decoded.name = name;
            1
        } else {
            0
        };

        decoded.ids.reserve(lines.len() - start_line);
        for &line in &lines[start_line..] {
            let id = std::str::from_utf8(line).map_err(|_| QueueCodeError::InvalidId)?;
            if !Self::is_safe_id(id) {
                return Err(QueueCodeError::InvalidId);
            }
            decoded.ids.push(id.to_owned());
        }
        Ok(decoded)
    }

    /// Decode raw file bytes with the `MAX_FILE_BYTES` limit.
    pub fn decode_file_bytes(bytes: &[u8]) -> Result<DecodedQueueCode, QueueCodeError> {
        if bytes.len() > Self::MAX_FILE_BYTES {
            return Err(QueueCodeError::TooLarge);
        }
        let text = String::from_utf8_lossy(bytes);
        Self::decode(&text)
    }

    /// Read at most `MAX_FILE_BYTES` from a reader and decode the code.
    pub fn decode_reader<R: Read>(reader: R) -> Result<DecodedQueueCode, QueueCodeError> {
        let mut limited = reader.take(Self::MAX_FILE_BYTES as u64 + 1);
        let mut bytes = Vec::new();
        limited
            .read_to_end(&mut bytes)
            .map_err(|_| QueueCodeError::Unreadable)?;
        Self::decode_file_bytes(&bytes)
    }

    /// Read a file (at most `MAX_FILE_BYTES`) and decode its queue code.
    pub fn decode_file(path: &Path) -> Result<DecodedQueueCode, QueueCodeError> {
        let file = File::open(path).map_err(|_| QueueCodeError::Unreadable)?;
        if let Ok(meta) = file.metadata()
            && meta.len() > Self::MAX_FILE_BYTES as u64
        {
            return Err(QueueCodeError::TooLarge);
        }
        Self::decode_reader(file)
    }

    /// Write a queue code to a file as one line of UTF-8 text with a line break at the end.
    pub fn write_file(path: &Path, code: &str) -> Result<(), QueueCodeError> {
        let mut file = File::create(path).map_err(|_| QueueCodeError::Unreadable)?;
        file.write_all(code.as_bytes())
            .and_then(|()| file.write_all(b"\n"))
            .and_then(|()| file.flush())
            .map_err(|_| QueueCodeError::Unreadable)
    }
}

fn validate_ids<S: AsRef<str>>(ids: &[S]) -> Result<(), QueueCodeError> {
    if ids.is_empty() {
        return Err(QueueCodeError::NoSongs);
    }
    if ids.len() > QueueCode::MAX_SONGS {
        return Err(QueueCodeError::TooLarge);
    }
    for id in ids {
        if !QueueCode::is_safe_id(id.as_ref()) {
            return Err(QueueCodeError::InvalidId);
        }
    }
    Ok(())
}

fn join_ids<S: AsRef<str>>(ids: &[S]) -> Vec<u8> {
    let mut payload = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            payload.push(b'\n');
        }
        payload.extend_from_slice(id.as_ref().as_bytes());
    }
    payload
}

fn normalize_playlist_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c == '\r' || c == '\n' || (c as u32) < 0x20 {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim();
    if trimmed.is_empty() {
        return String::from("Playlist");
    }
    let mut result = String::new();
    let mut utf16_len = 0;
    for c in trimmed.chars() {
        let len = c.len_utf16();
        if utf16_len + len > QueueCode::MAX_NAME_LENGTH {
            break;
        }
        result.push(c);
        utf16_len += len;
    }
    result
}

/// Compress the payload with the Qt `qCompress(payload, 9)` layout.
/// Then prepend the 4-byte CRC-32.
pub fn pack_payload(payload: &[u8]) -> Result<Vec<u8>, QueueCodeError> {
    let mut data = Vec::with_capacity(CHECKSUM_BYTES + 4 + payload.len());
    let checksum = QueueCode::crc32(payload);
    data.extend_from_slice(&checksum.to_be_bytes());
    let size = u32::try_from(payload.len()).map_err(|_| QueueCodeError::TooLarge)?;
    data.extend_from_slice(&size.to_be_bytes());
    if !payload.is_empty() {
        let mut encoder = ZlibEncoder::new(data, Compression::best());
        encoder
            .write_all(payload)
            .map_err(|_| QueueCodeError::Damaged)?;
        data = encoder.finish().map_err(|_| QueueCodeError::Damaged)?;
    }
    Ok(data)
}

fn decompress_payload(compressed: &[u8], payload_size: usize) -> Result<Vec<u8>, QueueCodeError> {
    if payload_size == 0 {
        if compressed.len() == 4 {
            return Ok(Vec::new());
        }
        let mut decoder = ZlibDecoder::new(&compressed[4..]).take(1);
        let mut probe = Vec::new();
        decoder
            .read_to_end(&mut probe)
            .map_err(|_| QueueCodeError::Damaged)?;
        if !probe.is_empty() {
            return Err(QueueCodeError::Damaged);
        }
        return Ok(Vec::new());
    }

    if compressed.len() <= 4 {
        return Err(QueueCodeError::Damaged);
    }

    let mut decoder = ZlibDecoder::new(&compressed[4..]).take(payload_size as u64 + 1);
    let mut payload = Vec::new();
    decoder
        .read_to_end(&mut payload)
        .map_err(|_| QueueCodeError::Damaged)?;
    if payload.len() > payload_size {
        return Err(QueueCodeError::Damaged);
    }
    if payload.is_empty() {
        return Err(QueueCodeError::Damaged);
    }
    Ok(payload)
}

fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

fn is_quote(c: char) -> bool {
    QUOTES.contains(c)
}

fn cleaned(text: &str, max_chars: usize) -> String {
    let mut result = String::with_capacity(text.len().min(max_chars));
    for c in text.chars() {
        if c.is_whitespace() || is_format_char(c) {
            continue;
        }
        result.push(c);
    }
    result.trim_matches(is_quote).to_owned()
}
