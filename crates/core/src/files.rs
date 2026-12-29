//! Where files are: a long random [key](FileKey), and names of our own under it (record 0009, Decision 18).
//!
//! A [`FilePath`] can only be made from those two. So no text from outside, such as the name of an upload or a part
//! of an address, ever becomes a path on a disk.

use std::fmt;

use crate::ports::Rng;
use crate::{Error, Result};

/// The letters of a key. Each stands for 6 random bits, and none has a meaning in an address or a path.
const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// Decision 51 of record 0001 asks for at least 256 random bits in everything that is a secret.
const KEY_LENGTH: usize = 43;
const LONGEST_NAME: usize = 64;

/// The part of an address that nobody can guess: 258 random bits. What is stored under a key never changes, so
/// something new always gets a new key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileKey(String);

impl FileKey {
    /// A new key from the platform's random source.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`] when the random source fails.
    pub fn generate(rng: &impl Rng) -> Result<Self> {
        let mut random = [0_u8; KEY_LENGTH];
        rng.fill_bytes(&mut random)?;
        let letter = |byte: u8| char::from(LETTERS[usize::from(byte) % LETTERS.len()]);
        Ok(Self(random.into_iter().map(letter).collect()))
    }

    /// The key of a file that nobody can get, for what is only shown.
    pub(crate) fn of_nothing() -> Self {
        Self("0".repeat(KEY_LENGTH))
    }

    /// The key that `text` is, as it comes back from an address or the database. `None` when it isn't one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let is_key = text.len() == KEY_LENGTH && text.bytes().all(|byte| LETTERS.contains(&byte));
        is_key.then(|| Self(text.to_owned()))
    }

    /// The key as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Where everything of this key is, and nothing else.
    #[must_use]
    pub fn folder(&self) -> String {
        format!("media/{}", self.0)
    }

    /// Where the file `name` of this key is. Names are our own, such as `960.webp`: small letters, digits, `-` and
    /// single dots inside.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the name has anything else.
    pub fn file(&self, name: &str) -> Result<FilePath> {
        let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
        let part = |part: &str| !part.is_empty() && part.bytes().all(known);
        if name.len() > LONGEST_NAME || !name.split('.').all(part) {
            return Err(Error::Invalid(format!("`{}` can't name a file", name.escape_debug())));
        }
        Ok(FilePath(format!("{}/{name}", self.folder())))
    }
}

/// Where a file is in the storage. See [`FileKey::file`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl FilePath {
    /// The path as text, with `/` between its parts.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FilePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{FileKey, KEY_LENGTH};
    use crate::Result;
    use crate::ports::Rng;

    /// Counts up from a number.
    struct From(u8);

    impl Rng for From {
        fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
            for (byte, number) in buffer.iter_mut().zip(self.0..) {
                *byte = number;
            }
            Ok(())
        }
    }

    #[test]
    fn a_key_is_made_of_random_bits_and_can_be_read_again() {
        let key = FileKey::generate(&From(0)).unwrap();
        assert_eq!(key.as_str(), "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopq");
        let other = FileKey::generate(&From(200)).unwrap();
        assert_eq!(other.as_str(), "IJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxy");
        assert_eq!(FileKey::parse(other.as_str()), Some(other));
    }

    #[test]
    fn nothing_else_is_a_key() {
        let whole = "a".repeat(KEY_LENGTH);
        assert!(FileKey::parse(&whole).is_some());
        for wrong in ["", "..", &whole[1..], &format!("{whole}a")] {
            assert_eq!(FileKey::parse(wrong), None, "{wrong}");
        }
        for wrong in ["/", "\\", ".", "%", "\0", " ", "\n", ":", "+", "="] {
            assert_eq!(FileKey::parse(&format!("{}{wrong}", &whole[1..])), None, "{wrong:?}");
        }
        // As long as a key in bytes, but not in letters.
        assert_eq!(FileKey::parse(&format!("a{}", "å".repeat(KEY_LENGTH / 2))), None);
    }

    #[test]
    fn only_our_own_names_become_paths() {
        let key = FileKey::parse(&"k".repeat(KEY_LENGTH)).unwrap();
        for name in ["960.webp", "still.webp", "drawing.svg", "original", "original-2.tar.gz"] {
            let path = key.file(name).unwrap();
            assert_eq!(path.to_string(), format!("media/{}/{name}", key.as_str()));
            assert_eq!(path.as_str(), path.to_string());
        }
        let long = "a".repeat(65);
        for name in [
            "",
            ".",
            "..",
            "../960.webp",
            "a/b",
            "a\\b",
            "/etc/passwd",
            "c:a",
            ".hidden",
            "a.",
            "a..b",
            "A.webp",
            "a b",
            "a\0",
            "a\n",
            "%2e%2e",
            "å.webp",
            &long,
        ] {
            assert!(key.file(name).is_err(), "{name:?}");
        }
    }
}
