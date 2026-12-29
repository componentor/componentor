//! The second review of how two people's work is put together: what one of them still sees, or has just written, isn't
//! taken away by the other's work without being named. What others wrote in something that is taken away is told by the server,
//! which knows for certain what whoever took it away had seen: `what_somebody_has_not_seen_is_told_however_it_was_saved`.

use std::collections::BTreeSet;

use super::*;

fn page(text: &str) -> Page {
    Page::from_new_text(text, &Elements::built_in(), &Counting::default()).unwrap()
}

fn merge(base: &Page, mine: &Page, theirs: &Page) -> (Page, Json) {
    let mut desk = Desk::new(&json!([]));
    desk.1 = Counting(Cell::new(900_000));
    let answer =
        desk.ask(json!({ "do": "merge", "base": base.to_json(), "mine": mine.to_json(), "theirs": theirs.to_json() }));
    (Page::from_json(&answer["page"], &Elements::built_in()).unwrap(), answer)
}

fn change(page: &Page, edits: &Json) -> Page {
    let mut desk = Desk(Builder::default(), Counting(Cell::new(70_000)));
    desk.ask(json!({ "do": "open", "page": page.to_json() }));
    desk.ask(json!({ "do": "edit", "edits": edits, "about": [] }));
    desk.0.page.clone()
}

fn id(page: &Page, words: &str) -> String {
    fn find(all: &Json, words: &str) -> Option<String> {
        all.as_array().into_iter().flatten().find_map(|one| {
            (one["props"]["text"] == words)
                .then(|| one["id"].as_str().unwrap().to_owned())
                .or_else(|| find(&one["slots"]["default"], words))
        })
    }
    find(&page.to_json()["root"], words).unwrap()
}

const TWO: &str = "<section><paragraph>Old</paragraph></section><section><paragraph>Keep me</paragraph></section>";

#[test]
fn what_others_moved_into_what_i_take_away_stays() {
    let base = page(TWO);
    let old = base.root()[0].id().to_string();
    let mine = change(&base, &json!([{ "do": "remove", "block": old }]));
    let theirs = change(
        &base,
        &json!([{ "do": "move", "block": id(&base, "Keep me"), "at": { "end_of": old } }]),
    );
    // And the other way: I move it, and they have taken away what I moved it into.
    for (mine, theirs) in [(&mine, &theirs), (&theirs, &mine)] {
        let (merged, answer) = merge(&base, mine, theirs);
        assert!(merged.to_text(false).contains("Keep me"), "{answer}");
    }
}

#[test]
fn each_moved_one_into_the_others() {
    let base =
        page("<section><grid><paragraph>X</paragraph></grid><container><paragraph>Y</paragraph></container></section>");
    let section = base.root()[0].to_json();
    let at = |one: usize| section["slots"]["default"][one]["id"].clone();
    let mine = change(
        &base,
        &json!([{ "do": "move", "block": at(0), "at": { "end_of": at(1) } }]),
    );
    let theirs = change(
        &base,
        &json!([{ "do": "move", "block": at(1), "at": { "end_of": at(0) } }]),
    );
    let (merged, answer) = merge(&base, &mine, &theirs);
    let text = merged.to_text(false);
    assert!(text.contains('X') && text.contains('Y'), "{answer}");
}

/// Anything that anybody can do, with texts written too. Every new text says who wrote it.
fn several(page: &Page, by: &str, from: u64) -> Page {
    fn all<'a>(blocks: &'a Json, found: &mut Vec<&'a Json>) {
        for block in blocks.as_array().into_iter().flatten() {
            found.push(block);
            all(&block["slots"]["default"], found);
        }
    }
    let dice = Counting(Cell::new(from));
    let roll = |to: usize| {
        let mut byte = [0; 2];
        dice.fill_bytes(&mut byte).unwrap();
        usize::from(u16::from_be_bytes(byte)) % to
    };
    let mut desk = Desk(Builder::default(), Counting(Cell::new(from + 5_000)));
    desk.ask(json!({ "do": "open", "page": page.to_json() }));
    for turn in 0..1 + roll(5) {
        let json = desk.0.page.to_json();
        let mut found = Vec::new();
        all(&json["root"], &mut found);
        if found.is_empty() {
            break;
        }
        let (one, other) = (
            found[roll(found.len())]["id"].clone(),
            found[roll(found.len())]["id"].clone(),
        );
        let place = ["after", "before", "end_of"][roll(3)];
        let words = format!("{by} {turn}");
        let edit = match roll(7) {
            0 => json!({ "do": "remove", "block": one }),
            1 | 2 => json!({ "do": "move", "block": one, "at": { place: other } }),
            3 | 4 => json!({ "do": "replace_text", "block": one, "text": words }),
            5 => json!({ "do": "wrap", "blocks": [one], "in": { "type": "core/container" } }),
            _ => {
                json!({ "do": "insert", "at": { place: one }, "block": { "type": "core/paragraph", "props": { "text": words } } })
            }
        };
        desk.try_to(&json!({ "do": "edit", "edits": [edit], "about": [] }));
    }
    desk.0.page.clone()
}

/// Each element's id and what it says.
fn says(page: &Page) -> Vec<(String, String)> {
    fn walk(all: &Json, found: &mut Vec<(String, String)>) {
        for one in all.as_array().into_iter().flatten() {
            let text = one["props"]["text"].as_str().unwrap_or_default();
            found.push((one["id"].as_str().unwrap().into(), text.into()));
            walk(&one["slots"]["default"], found);
        }
    }
    let mut found = Vec::new();
    walk(&page.to_json()["root"], &mut found);
    found
}

#[test]
fn what_both_still_have_is_there_whatever_they_did() {
    let base = page(
        "<section><heading level=\"2\">A</heading><paragraph>B</paragraph><list><list-item>C</list-item><list-item>D</list-item></list></section>\
         <section><container><paragraph>E</paragraph></container><grid><paragraph>F</paragraph><container/></grid></section><paragraph>G</paragraph>",
    );
    let was: std::collections::BTreeMap<_, _> = says(&base).into_iter().collect();
    let (mut lost, mut unsaid, mut first) = (0, [0, 0], None);
    for turn in 0..3_000_u64 {
        let mine = several(&base, "mine", 1_000_000 + turn * 100_000);
        let theirs = several(&base, "theirs", 1_050_000 + turn * 100_000);
        let (merged, answer) = merge(&base, &mine, &theirs);
        let there: BTreeSet<String> = says(&merged).into_iter().map(|(id, _)| id).collect();
        let named = answer["left_out"].to_string() + &answer["elsewhere"].to_string();
        let (of_mine, of_theirs) = (says(&mine), says(&theirs));
        let has = |all: &[(String, String)], id: &str| all.iter().any(|(one, _)| one == id);
        for (id, text) in of_mine.iter().filter(|(_, text)| !text.is_empty()) {
            if has(&of_theirs, id) && !there.contains(id) && !named.contains(id.as_str()) {
                lost += 1;
                first.get_or_insert_with(|| {
                    format!(
                        "turn {turn}: {text}\n{}\n---\n{}\n---\n{}\n{answer}",
                        mine.to_text(false),
                        theirs.to_text(false),
                        merged.to_text(false)
                    )
                });
            }
        }
        for (all, at) in [(&of_mine, 0), (&of_theirs, 1)] {
            for (id, text) in all.iter() {
                let is_changed = was.get(id).is_some_and(|was| was != text);
                if is_changed && !there.contains(id) && !named.contains(id.as_str()) {
                    unsaid[at] += 1;
                }
            }
        }
    }
    println!("lost without a word: {lost}; changed texts that went without a word, mine and theirs: {unsaid:?}");
    assert_eq!(lost, 0, "{}", first.unwrap_or_default());
}

/// Around it, and in it.
#[test]
fn the_other_way_round_nothing_is_lost_either() {
    let base = page(TWO);
    let keep = id(&base, "Keep me");
    let mine = change(
        &base,
        &json!([{ "do": "wrap", "blocks": [keep], "in": { "type": "core/container" } }]),
    );
    let theirs = change(
        &base,
        &json!([{ "do": "replace_text", "block": keep, "text": "By them" }]),
    );
    for (mine, theirs) in [(&mine, &theirs), (&theirs, &mine)] {
        let (merged, answer) = merge(&base, mine, theirs);
        assert!(merged.to_text(false).contains("By them"), "{answer}");
    }
}
