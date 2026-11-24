//! Join key of a group session: 6 characters from 0-9, A-Z, and a-z. Port of `src/group/joinkey.*`.
//! The key is the password of the key exchange. It is never sent on the network.

/// The number of characters of a join key.
pub const LENGTH: usize = 6;

const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Return true when the text has the right length and only allowed characters.
/// A character outside ASCII is never allowed, so the byte length equals the character count.
pub fn is_valid(text: &str) -> bool {
    text.len() == LENGTH && text.bytes().all(|byte| ALPHABET.contains(&byte))
}

/// Make a new random key with the random generator of the operating system.
/// Return `None` when the system cannot give random bytes.
pub fn generate() -> Option<String> {
    // The largest multiple of 62 below 256 is 248. A byte of 248 or more is dropped, so every character has the same chance.
    const LIMIT: u8 = (256 / ALPHABET.len() * ALPHABET.len()) as u8;
    let mut key = String::with_capacity(LENGTH);
    let mut buffer = [0u8; 16];
    while key.len() < LENGTH {
        getrandom::fill(&mut buffer).ok()?;
        for &byte in buffer.iter().filter(|&&byte| byte < LIMIT) {
            if key.len() < LENGTH {
                key.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
            }
        }
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_valid_cases() {
        // The cases of tst_joinkey.cpp.
        let cases = [
            ("mixed", "aZ09bY", true),
            ("too short", "aZ09b", false),
            ("too long", "aZ09bYc", false),
            ("symbol", "aZ09b-", false),
            ("space", "aZ09b ", false),
            ("non ascii", "aZ09b\u{e9}", false),
            ("empty", "", false),
        ];
        for (name, text, valid) in cases {
            assert_eq!(is_valid(text), valid, "{name}");
        }
    }

    #[test]
    fn is_valid_rejects_more_inputs() {
        // The byte length of a two-byte character plus 4 letters is 6: the check shall still fail.
        assert!(!is_valid("\u{e9}abcd"));
        assert!(!is_valid("abcd\u{e9}"));
        // The characters next to the ranges.
        for text in ["/00000", ":00000", "@00000", "[00000", "`00000", "{00000"] {
            assert!(!is_valid(text), "{text}");
        }
        assert!(is_valid("09AZaz"));
        assert!(!is_valid("abc\0de"));
    }

    #[test]
    fn generated_keys_are_valid_and_differ() {
        let first = generate().unwrap();
        let second = generate().unwrap();
        assert!(is_valid(&first));
        assert!(is_valid(&second));
        assert_ne!(first, second);
    }

    #[test]
    fn generated_keys_use_the_whole_alphabet() {
        let mut seen = [false; 62];
        for _ in 0..2000 {
            for byte in generate().unwrap().bytes() {
                let index = ALPHABET
                    .iter()
                    .position(|&candidate| candidate == byte)
                    .unwrap();
                seen[index] = true;
            }
        }
        assert!(seen.iter().all(|&flag| flag));
    }
}
