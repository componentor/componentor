//! What a plugin is written with (record 0018).
//!
//! A plugin is a set of functions that the site calls. Each takes one input and gives one output, which can be anything
//! that `serde` can turn into JSON. It can ask the site with [`ask`], and it can reach nothing else.
//!
//! ```
//! use componentor_plugin_sdk::{Error, plugin};
//!
//! fn better_title(title: String) -> Result<String, Error> {
//!     Ok(title.replace("...", "…"))
//! }
//!
//! plugin! {
//!     "title" => better_title,
//! }
//! ```
//!
//! Build it as a `cdylib` for `wasm32-unknown-unknown`.
//!
//! **Every call starts afresh.** Nothing that a function leaves in memory is there in the next call.
//!
//! The site calls them at its [hooks]. What a plugin can ask for:
//!
//! - its [settings], which the owner chooses on a page that the site makes
//! - its own [tables], where it keeps what it must remember
//! - what is [published](entries), and who the [users] are
//! - other servers, over the [network], with secrets that it can use and not read
//! - [emails] to the owner
//! - whether a [signature](signatures) is right
//! - the [time](now), and something that [nobody can guess](random)
//!
//! What it can bring:
//!
//! - [elements] for the website builder
//! - [pages] of its own in the dashboard
//! - [addresses] that forms and other servers send to
//! - [tools] for the AI that people have connected
//! - [types] of content, with fields of their own
//!
//! Its tests run without a site: [testing] has a stand-in. `docs/plugins/` in the repository says how to begin.
#![allow(unsafe_code)]

pub mod addresses;
pub mod api;
pub mod elements;
pub mod emails;
pub mod entries;
pub mod hooks;
pub mod network;
pub mod offers;
pub mod pages;
pub mod settings;
pub mod signatures;
pub mod tables;
#[cfg(not(target_family = "wasm"))]
pub mod testing;
pub mod times;
pub mod tools;
pub mod types;
pub mod users;
pub mod webhooks;

use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why something didn't work, in words. The site writes what a function returns in its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    pub fn new(why: impl Into<String>) -> Self {
        Self(why.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// So that `?` works with every error. That is why this one isn't a `std::error::Error` itself.
impl<E: std::error::Error> From<E> for Error {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

/// Ask the site something, and wait for the answer.
///
/// # Errors
///
/// When the site says no, or answers something else than was expected.
pub fn ask<Answer: DeserializeOwned>(question: &impl Serialize) -> Result<Answer, Error> {
    let answer = inside::ask(serde_json::to_vec(question)?);
    inside::read(&answer)?.map_err(Error)
}

/// The time, in milliseconds since 1970. A plugin has no clock of its own.
///
/// # Errors
///
/// When there is no site to ask.
pub fn now() -> Result<i64, Error> {
    ask(&serde_json::json!({ "ask": "now" }))
}

/// What the site says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Site {
    pub name: String,
    /// Such as `https://example.com`, without a `/` at the end, for a link in an email or for a server that leads people back.
    /// `None` when it's nowhere on the internet and not on this computer either.
    pub address: Option<String>,
    /// Its main language, such as `en`.
    pub language: String,
}

/// What the site is called, and where it is.
///
/// # Errors
///
/// When there is no site to ask.
pub fn site() -> Result<Site, Error> {
    ask(&serde_json::json!({ "ask": "site" }))
}

/// 64 letters and digits that nobody can guess, such as for the address of something that only one visitor may see. A plugin has
/// no chance of its own either.
///
/// # Errors
///
/// When there is no site to ask.
pub fn random() -> Result<String, Error> {
    ask(&serde_json::json!({ "ask": "random" }))
}

/// Say which functions the site can call, and by which names. Once in each plugin.
#[macro_export]
macro_rules! plugin {
    ($($name:literal => $function:expr),* $(,)?) => {
        /// Make room for a message from the site.
        #[unsafe(no_mangle)]
        extern "C" fn reserve(length: usize) -> *mut u8 {
            $crate::inside::reserve(length)
        }

        /// Answer a request, which is in room that `reserve` made.
        #[unsafe(no_mangle)]
        extern "C" fn call(from: *mut u8, length: usize) -> u64 {
            // SAFETY: only the site calls this, with what `reserve` gave it.
            let request = unsafe { $crate::inside::take(from, length) };
            $crate::inside::answer(&request, |name, input| match name {
                $($name => Some($crate::inside::run($function, input)),)*
                _ => None,
            })
        }

        /// One of them by its name, for `Site::try_examples` of the stand-in.
        #[cfg(test)]
        #[allow(dead_code)]
        fn call_by_name(name: &str, input: $crate::inside::Value) -> Option<Result<Vec<u8>, $crate::Error>> {
            match name {
                $($name => Some($crate::inside::run($function, input)),)*
                _ => None,
            }
        }
    };
}

/// What [`plugin!`] needs. The other side of it is `inside/engine.rs` in `componentor-plugin-host`.
#[doc(hidden)]
pub mod inside {
    use serde::de::DeserializeOwned;
    use serde::{Deserialize, Serialize};
    pub use serde_json::Value;

    use super::Error;

    #[derive(Deserialize)]
    struct Request {
        function: String,
        #[serde(default)]
        input: Value,
    }

    /// The two forms of every answer.
    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Answer<T> {
        Ok(T),
        Error(String),
    }

    #[must_use]
    pub fn reserve(length: usize) -> *mut u8 {
        Box::leak(vec![0; length].into_boxed_slice()).as_mut_ptr()
    }

    /// # Safety
    ///
    /// It must be what [`reserve`] gave for this length, and nobody else may use it.
    #[must_use]
    pub unsafe fn take(from: *mut u8, length: usize) -> Vec<u8> {
        // SAFETY: a box of so many bytes was made there, and leaked.
        unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(from, length)) }.into_vec()
    }

    /// Where a text begins and how long it is, in one number. The site reads it after the call, so it's never given back.
    #[must_use]
    pub fn give(text: Vec<u8>) -> u64 {
        let text = Box::leak(text.into_boxed_slice());
        (text.as_ptr() as u64) << 32 | text.len() as u64
    }

    pub fn run<Input: DeserializeOwned, Output: Serialize>(
        function: impl FnOnce(Input) -> Result<Output, Error>,
        input: Value,
    ) -> Result<Vec<u8>, Error> {
        let output = function(serde_json::from_value(input)?)?;
        Ok(serde_json::to_vec(&Answer::Ok(output))?)
    }

    pub fn answer(request: &[u8], run: impl FnOnce(&str, Value) -> Option<Result<Vec<u8>, Error>>) -> u64 {
        let answer = serde_json::from_slice(request)
            .map_err(Error::from)
            .and_then(|Request { function, input }| {
                run(&function, input)
                    .unwrap_or_else(|| Err(Error::new(format!("the plugin has no function `{function}`"))))
            });
        give(answer.unwrap_or_else(|Error(why)| {
            // A text is always JSON.
            serde_json::to_vec(&Answer::<()>::Error(why)).unwrap_or_default()
        }))
    }

    pub fn read<T: DeserializeOwned>(answer: &[u8]) -> Result<Result<T, String>, Error> {
        Ok(match serde_json::from_slice(answer)? {
            Answer::Ok(value) => Ok(value),
            Answer::Error(why) => Err(why),
        })
    }

    #[cfg(target_family = "wasm")]
    pub(super) fn ask(question: Vec<u8>) -> Vec<u8> {
        #[link(wasm_import_module = "site")]
        unsafe extern "C" {
            #[link_name = "ask"]
            fn site_ask(from: *const u8, length: usize) -> u64;
        }
        // SAFETY: the site only reads the question. Its answer is in room that it got from `reserve`.
        #[allow(clippy::cast_possible_truncation)] // Two numbers of 32 bits in one.
        unsafe {
            let answer = site_ask(question.as_ptr(), question.len());
            take((answer >> 32) as usize as *mut u8, (answer & 0xffff_ffff) as usize)
        }
    }

    /// Outside a site, such as in the plugin's own tests, the stand-in answers.
    #[cfg(not(target_family = "wasm"))]
    #[allow(clippy::needless_pass_by_value)] // As the other one.
    pub(super) fn ask(question: Vec<u8>) -> Vec<u8> {
        super::testing::answer(&question)
    }
}

/// What the documentation has in Rust must work too.
#[cfg(doctest)]
mod documentation {
    #[doc = include_str!("../../../docs/plugins/asking.md")]
    struct Asking;
    #[doc = include_str!("../../../docs/plugins/content-types.md")]
    struct ContentTypes;
    #[doc = include_str!("../../../docs/plugins/pages-and-addresses.md")]
    struct PagesAndAddresses;
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// What a function answers, as the site reads it.
    fn called(request: &str, function: fn(u32) -> Result<u32, Error>) -> Value {
        let mut answer = Vec::new();
        inside::answer(request.as_bytes(), |name, input| {
            let ran = (name == "double").then(|| inside::run(function, input))?;
            answer = ran
                .as_ref()
                .map_or_else(|error| error.to_string().into_bytes(), Clone::clone);
            Some(ran)
        });
        serde_json::from_slice(&answer).unwrap_or_else(|_| String::from_utf8(answer).unwrap().into())
    }

    #[test]
    fn a_function_gets_its_input_and_gives_its_output() {
        let double = |number: u32| number.checked_mul(2).ok_or_else(|| Error::new("too large"));
        assert_eq!(called(r#"{"function":"double","input":4}"#, double), json!({ "ok": 8 }));
        let too_large = r#"{"function":"double","input":4000000000}"#;
        assert_eq!(called(too_large, double), json!("too large"));
        let other_kind = called(r#"{"function":"double","input":"four"}"#, double);
        assert!(other_kind.as_str().unwrap().contains("invalid type"), "{other_kind}");
    }

    #[test]
    fn what_the_site_answers_is_read() {
        assert_eq!(inside::read::<u32>(br#"{"ok":7}"#), Ok(Ok(7)));
        assert_eq!(inside::read::<u32>(br#"{"error":"no"}"#), Ok(Err("no".to_owned())));
        assert!(inside::read::<u32>(b"nothing").is_err());
        assert_eq!(ask::<Value>(&1), Err(Error::new("there is no site to ask here")));
    }

    #[test]
    fn room_is_taken_back() {
        let from = inside::reserve(5);
        // SAFETY: it's what `reserve` gave.
        unsafe {
            std::ptr::copy_nonoverlapping(b"hello".as_ptr(), from, 5);
            assert_eq!(inside::take(from, 5), b"hello");
            assert!(inside::take(inside::reserve(0), 0).is_empty());
        }
    }
}
