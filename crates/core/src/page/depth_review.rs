//! What a review of the limit on levels in 0.2.1 looked at: how much stack a page at that limit takes, and how much work one
//! comparison can take.

use std::collections::BTreeSet;
use std::process::Command;

use serde_json::{Value as Json, json};

use super::flat::Flat;
use super::tests::Dice;
use super::{Edit, Effort, Elements, Look, Page, Pictures, Word};

fn id(letter: char, number: usize) -> String {
    format!("{letter}{number:09}")
}

/// Edits that put lists inside each other, 20 levels each, as deep as `edits` times that.
fn deeper(edits: usize) -> Vec<Edit> {
    let edit = |number: usize| {
        let inside = (0..10).rev().fold(json!([]), |inside, level| {
            json!([{ "id": id('a', number * 10 + level), "type": "core/list", "slots": { "default": [
                { "id": id('b', number * 10 + level), "type": "core/list-item", "props": { "text": "" },
                  "slots": { "default": inside } }] } }])
        });
        let at = if number == 0 {
            Json::Null
        } else {
            json!(id('b', number * 10 - 1))
        };
        let edit = json!({ "do": "insert", "block": inside[0], "at": { "end_of": at } });
        Edit::from_json(edit.as_object().unwrap()).unwrap().unwrap()
    };
    (0..edits).map(edit).collect()
}

/// Everything that walks a page, at the most levels there can be, on a stack of this many KiB.
fn walk_all(stack: usize) {
    let doing = std::thread::Builder::new().stack_size(stack * 1024).spawn(|| {
        for edits in [5, 6, 99] {
            let error = Page::default().edited(&deeper(edits), &Dice::new(1)).unwrap_err();
            assert!(error.to_string().contains("20 levels"), "{error}");
        }
        let mut flat = Flat::new(&Page::default());
        for (number, edit) in deeper(8).iter().enumerate() {
            let Edit::Insert { block, .. } = edit else {
                unreachable!()
            };
            let json = json!({ "format": 1, "root": [with_versions(block)] });
            let page = Page::from_json(&json, &Elements::built_in()).unwrap();
            let slot = (number > 0).then(|| (id('b', number * 10 - 1).parse().unwrap(), "default".to_owned()));
            flat.add(&page.root, slot);
        }
        let deep = flat.take_page();
        assert_eq!(deep.elements().count(), 100);
        let other = deep.clone();
        assert!(deep == other);
        let empty = Page::default();
        assert_eq!(empty.differences(&deep).len(), 100);
        assert!(deep.to_html(&Look::plain(&Pictures::default())).len() > 100);
        assert!(deep.to_json().to_string().len() > 100 && format!("{deep:?}").len() > 100);
        assert_eq!(deep.outline().len(), 100);
        let _ = (
            deep.to_plain_text(),
            deep.without(&BTreeSet::new()),
            deep.revert(&empty, &other),
        );
    });
    doing.unwrap().join().unwrap();
}

fn with_versions(block: &Json) -> Json {
    let mut block = block.clone();
    block["version"] = json!(1);
    if block.get("props").is_none() {
        block["props"] = json!({});
    }
    if let Some(inside) = block["slots"]["default"].as_array_mut() {
        inside.iter_mut().for_each(|one| *one = with_versions(one));
    }
    block
}

/// The least that this code runs on is 1 MiB (wasm). It must be enough with room to spare.
#[test]
fn a_hundred_levels_take_a_small_part_of_the_smallest_stack() {
    const CHILD: &str = "COMPONENTOR_REVIEW_STACK";
    if let Ok(size) = std::env::var(CHILD) {
        return walk_all(size.parse().unwrap());
    }
    let test = "page::depth_review::a_hundred_levels_take_a_small_part_of_the_smallest_stack";
    let mut least = 0;
    for size in [1024, 512, 384, 256, 192, 128, 96, 64, 48] {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture"])
            .env(CHILD, size.to_string())
            .output()
            .unwrap();
        if !child.status.success() {
            eprintln!(
                "{size} KiB is too little: {}",
                String::from_utf8_lossy(&child.stderr)
                    .lines()
                    .take(3)
                    .collect::<String>()
            );
            break;
        }
        least = size;
    }
    eprintln!("{least} KiB is enough");
    assert!((1..=512).contains(&least));
}

fn signs(dice: &Dice, letters: &[u8]) -> String {
    (0..999)
        .map(|_| char::from(letters[usize::try_from(dice.next() >> 60).unwrap() % letters.len()]))
        .collect()
}

fn full(dice: &Dice, letters: &[u8]) -> Page {
    let one = |number: usize| json!({ "id": id('p', number), "type": "core/paragraph", "version": 1, "props": { "text": signs(dice, letters) } });
    let root: Vec<_> = (0..1_850).map(one).collect();
    Page::from_json(&json!({ "format": 1, "root": root }), &Elements::built_in()).unwrap()
}

/// Two versions of a page of 2 MB, where each of many texts is as costly to compare as one may be. What it takes is
/// counted in steps and not in seconds, which another program can take too.
#[test]
fn two_large_versions_take_only_so_much_work() {
    let dice = Dice::new(1);
    let (was, now) = (full(&dice, b"!?.,"), full(&dice, b"!?.,"));
    let effort = Effort::default();
    let differences: Vec<_> = was.differences_within(&now, &effort).collect();
    assert_eq!(differences.len(), 1_850);
    let spent = effort.spent();
    assert!(spent > Effort::most() / 2 && spent <= Effort::most(), "{spent}");
    let mut as_a_whole = 0;
    for one in &differences {
        // Word by word or as a whole, it's what was there and what is there now.
        let (mut before, mut after) = (String::new(), String::new());
        for word in &one.words {
            let (Word::Same(text) | Word::Removed(text) | Word::Added(text)) = word;
            if !matches!(word, Word::Added(_)) {
                before.push_str(text);
            }
            if !matches!(word, Word::Removed(_)) {
                after.push_str(text);
            }
        }
        assert_eq!(
            (json!(before), json!(after)),
            (one.was["text"].clone(), one.now["text"].clone())
        );
        as_a_whole += usize::from(one.words.len() <= 4);
    }
    assert!((1_800..1_850).contains(&as_a_whole), "{as_a_whole}");
}
