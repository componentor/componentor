//! The forms plugin (record 0018, Decision 47). `../plugin.json` goes with it, and its elements are in `../elements`.
//!
//! The site says which form somebody has sent, as it's published, and what was in its fields. So what a form asks for is never
//! what a visitor says that it asks for.

mod answers;
mod words;

use std::collections::BTreeMap;

use componentor_plugin_sdk::addresses::{Answer, Came, Inside, Page, What};
use componentor_plugin_sdk::emails::{self, Letter};
use componentor_plugin_sdk::tables::Changes;
use componentor_plugin_sdk::{Error, now, plugin};

use self::words::Words;

/// The field that nobody sees. Whoever fills it in is a program.
const TRAP: &str = "leave-empty";
/// The longest answer to one question, in characters.
const LONGEST: usize = 5_000;
const MOST_QUESTIONS: usize = 100;

plugin! {
    "send" => send,
    "answers" => answers::show,
    "delete" => answers::delete,
}

/// A question, with what somebody has answered.
type Said = (String, String);

fn send(came: Came) -> Result<Answer, Error> {
    let words = Words::of(&came.language);
    let Some(from) = &came.from else {
        return Ok(Answer::text(400, words.nothing));
    };
    let form = &from.element;
    let thanks = || {
        let text = Some(form.text("thanks").trim()).filter(|text| !text.is_empty());
        Answer::page(words.thanks, text.unwrap_or(words.received))
    };
    if !came.field(TRAP).is_empty() {
        return Ok(thanks());
    }
    let read = match read(form, &came.fields, words) {
        Ok(read) => read,
        Err(wrong) => {
            let page = Page {
                title: words.not_yet.to_owned(),
                text: vec![words.go_back.to_owned()],
                list: wrong,
            };
            return Ok(Answer::new(422, What::Page(page)));
        }
    };
    let name = Some(form.text("name").trim()).filter(|name| !name.is_empty());
    let name = short(name.unwrap_or(&from.title));
    let made = Changes::new().insert("answers", |mut row| {
        if let Some(email) = &read.email {
            row = row.set("email", email.to_lowercase());
        }
        row.set("form", if name.is_empty() { words.form } else { &name })
            .set("page", short(&from.title))
            .set(
                "address",
                short(
                    from.entry
                        .as_ref()
                        .and_then(|entry| entry.address.as_deref())
                        .unwrap_or_default(),
                ),
            )
            .set("who", short(&read.who))
            .set("said", serde_json::to_string(&read.said).unwrap_or_default())
            .set("at", now().unwrap_or_default())
    });
    made.make()?;
    // The answer is kept, whatever becomes of the email.
    let text: Vec<_> = read
        .said
        .iter()
        .map(|(asked, said)| format!("{asked}\n{said}"))
        .collect();
    let _ = emails::send(&Letter {
        to: "to".to_owned(),
        subject: format!("{}: {name}", words.new_answer),
        text: text.join("\n\n"),
    });
    Ok(thanks())
}

/// What somebody has answered.
#[derive(Debug, Default, PartialEq, Eq)]
struct Read {
    said: Vec<Said>,
    /// Who it's from, in the list: the email address, or else the first short answer.
    who: String,
    email: Option<String>,
}

/// Read the answers to the questions in a form, or say what is wrong with them.
fn read(form: &Inside, fields: &BTreeMap<String, Vec<String>>, words: &Words) -> Result<Read, Vec<String>> {
    let (mut read, mut wrong) = (Read::default(), Vec::new());
    let questions = form.all().into_iter();
    let questions = questions.filter(|one| {
        matches!(
            one.ty.as_str(),
            "forms/question" | "forms/choice" | "forms/several" | "forms/dropdown"
        )
    });
    for one in questions.take(MOST_QUESTIONS) {
        let label = Some(one.text("label").trim()).filter(|label| !label.is_empty());
        let label = label.unwrap_or(words.question);
        let given = fields.get(&one.id).map(Vec::as_slice).unwrap_or_default();
        let mut given: Vec<_> = given
            .iter()
            .map(|one| one.trim())
            .filter(|one| !one.is_empty())
            .collect();
        let is_question = one.ty == "forms/question";
        if !is_question {
            // Only what can be chosen there.
            given.retain(|said| one.inside.iter().any(|offered| offered.text("text").trim() == *said));
        }
        if one.ty != "forms/several" {
            given.truncate(1);
        }
        let said = given.join(", ");
        if said.is_empty() {
            if one.is_on("required") {
                wrong.push(words.missing(label));
            }
            continue;
        }
        let kind = one.text("kind");
        if said.chars().count() > LONGEST {
            wrong.push(words.too_long(label));
        } else if is_question && !fits(kind, &said) {
            wrong.push(words.not_like_that(label));
        }
        if is_question && kind == "email" && read.email.is_none() {
            read.email = Some(said.clone());
        }
        if is_question && kind != "long" && read.who.is_empty() {
            read.who.clone_from(&said);
        }
        read.said.push((label.to_owned(), said));
    }
    if wrong.is_empty() && read.said.is_empty() {
        wrong.push(words.nothing.to_owned());
    }
    if let Some(email) = &read.email {
        read.who.clone_from(email);
    }
    if wrong.is_empty() { Ok(read) } else { Err(wrong) }
}

/// Whether an answer is what the question asks for. The browser says it first, so this is for the others.
fn fits(kind: &str, said: &str) -> bool {
    let is_digit = |letter: char| letter.is_ascii_digit();
    match kind {
        "email" => {
            let halves = said.split_once('@');
            let is_one =
                halves.is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !host.contains('@'));
            is_one && said.len() <= 191 && !said.contains(|letter: char| letter.is_whitespace() || letter.is_control())
        }
        "number" => {
            // `NaN` and `inf` are numbers to Rust.
            let plain = said.replace(',', ".").replace([' ', '\u{a0}'], "");
            said.contains(is_digit) && plain.parse::<f64>().is_ok_and(f64::is_finite)
        }
        "phone" => said.contains(is_digit),
        "date" => said.len() == 10 && said.split('-').count() == 3 && said.contains(is_digit),
        _ => true,
    }
}

/// So much of it that it can be in a column, on one line.
fn short(text: &str) -> String {
    let line: Vec<_> = text.split_whitespace().collect();
    line.join(" ").chars().take(200).collect()
}

#[cfg(test)]
mod tests;
