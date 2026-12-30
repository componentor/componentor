//! A plugin for the trials. The honest functions are what a plugin does. The others are what a bad one tries.
//!
//! The interface: the plugin exports its memory, `reserve` (room for a text that the site hands over) and `call`. It
//! imports one function, `ask`. A text is where it begins and how long it is, both in one number of 64 bits.
#![allow(unsafe_code)]

use std::hint::black_box;

use serde_json::{Value, json};

#[link(wasm_import_module = "site")]
unsafe extern "C" {
    #[link_name = "ask"]
    fn site_ask(from: *const u8, length: usize) -> u64;
}

fn pack(text: Vec<u8>) -> u64 {
    let text = text.leak();
    ((text.as_ptr() as u64) << 32) | text.len() as u64
}

fn unpack(text: u64) -> Vec<u8> {
    let (from, length) = ((text >> 32) as usize, (text & 0xffff_ffff) as usize);
    // SAFETY: it's the room that `reserve` gave out, which nobody else has.
    unsafe { Vec::from_raw_parts(from as *mut u8, length, length) }
}

#[unsafe(no_mangle)]
extern "C" fn reserve(length: usize) -> *mut u8 {
    vec![0; length].leak().as_mut_ptr()
}

fn ask(question: &Value) -> Value {
    let question = question.to_string();
    // SAFETY: the site only reads the question, and answers with a text in room that it reserved.
    let answer = unpack(unsafe { site_ask(question.as_ptr(), question.len()) });
    serde_json::from_slice(&answer).unwrap_or_default()
}

#[unsafe(no_mangle)]
extern "C" fn call(from: *mut u8, length: usize) -> u64 {
    let request = unpack(((from as u64) << 32) | length as u64);
    let request: Value = serde_json::from_slice(&request).unwrap_or_default();
    let input = &request["input"];
    let answer = match request["function"].as_str().unwrap_or_default() {
        "title" => json!({ "title": better(input["title"].as_str().unwrap_or_default()) }),
        "titles" => {
            let entries = input["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
            Value::Array(
                entries
                    .iter()
                    .map(|entry| json!({ "id": entry["id"], "title": better(entry["title"].as_str().unwrap_or_default()) }))
                    .collect(),
            )
        }
        "ask" => {
            let entry = ask(&json!({ "get": "entry", "id": input["id"] }));
            json!({ "title": better(entry["title"].as_str().unwrap_or_default()) })
        }
        #[cfg(feature = "large")]
        "page" => large::page(input),
        "remember" => {
            static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            json!(CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1)
        }

        // From here on, a plugin that means harm, or has a mistake in it.
        "loop" => {
            let mut number = 0_u64;
            loop {
                number = black_box(number.wrapping_add(1));
            }
        }
        "memory" => {
            let mut all: Vec<Vec<u8>> = Vec::new();
            loop {
                all.push(black_box(vec![1; 1 << 20]));
            }
        }
        "recursion" => json!(deeper(1)),
        "panic" => panic!("a mistake"),
        "ask-forever" => loop {
            ask(&json!({ "get": "entry", "id": 1 }));
        },
        "ask-large" => ask(&json!("x".repeat(10_000_000))),
        "answer-large" => json!("x".repeat(10_000_000)),
        "answer-outside" => return u64::MAX,
        "answer-null" => return 0,
        "answer-no-json" => return pack(b"{\"title\": \"no end".to_vec()),
        "answer-deep" => return pack(vec![b'['; 900_000]),
        "answer-other-shape" => json!([[["not what was asked for"]]]),
        other => json!({ "no such function": other }),
    };
    pack(answer.to_string().into_bytes())
}

fn better(title: &str) -> String {
    title.replace("...", "…").trim().to_owned()
}

#[inline(never)]
fn deeper(depth: u64) -> u64 {
    if black_box(depth) == 0 {
        0
    } else {
        black_box(deeper(depth + 1)) + 1
    }
}

#[cfg(feature = "large")]
mod large {
    use serde_json::{Value, json};

    pub fn page(input: &Value) -> Value {
        let text = input["text"].as_str().unwrap_or_default();
        let mut html = String::new();
        pulldown_cmark::html::push_html(
            &mut html,
            pulldown_cmark::Parser::new_ext(text, pulldown_cmark::Options::all()),
        );
        let pattern = input["pattern"].as_str().unwrap_or(r"\b\p{Lu}\w+\b");
        let names = regex::Regex::new(pattern).map_or(0, |pattern| pattern.find_iter(text).count());
        let mut pages = minijinja::Environment::new();
        let template = input["template"]
            .as_str()
            .unwrap_or("<main>{{ html|safe }}</main>{{ names }}");
        let page = pages
            .add_template("page", template)
            .and_then(|()| pages.get_template("page"))
            .and_then(|page| page.render(minijinja::context! { html, names }));
        json!({ "page": page.unwrap_or_default() })
    }
}
