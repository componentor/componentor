//! What an honest plugin does, and what a bad one tries. `tests/all/` builds it from here.

use std::hint::black_box;
use std::sync::atomic::{AtomicU32, Ordering};

use componentor_plugin_sdk::addresses::Came;
use componentor_plugin_sdk::elements::Asked;
use componentor_plugin_sdk::hooks::{
    self, Happened, Sent, Tag, Verdict, document_title, head_tags, pre_publish_post, pre_trash_post, send_email,
    the_content, the_excerpt, the_title,
};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::types::{Saved, Saving};
use componentor_plugin_sdk::{Error, api, ask, pages, plugin, times};
use serde_json::{Value, json};

plugin! {
    "title" => |title: String| Ok(better(&title)),
    "titles" => |titles: Vec<String>| Ok(titles.iter().map(|title| better(title)).collect::<Vec<_>>()),
    // Passes a question on, and answers with what the site said.
    "ask" => |question: Value| ask::<Value>(&question),
    "ask often" => |often: u32| (0..often).try_for_each(|number| ask::<Value>(&number).map(drop)),
    "count" => |(): ()| Ok(CALLS.fetch_add(1, Ordering::Relaxed)),
    "say no" => |why: String| Err::<(), _>(Error::new(why)),
    "length" => |text: String| Ok(text.len()),
    // So many megabytes, all of them written to.
    "take" => |megabytes: usize| Ok(black_box(vec![1_u8; megabytes << 20]).len()),
    // Takes that, asks, and gives the answer.
    "take and ask" => |megabytes: usize| {
        let taken = black_box(vec![1_u8; megabytes << 20]);
        ask::<Value>(&json!("wait")).map(|_| taken.len())
    },

    "loop" => |(): ()| Ok(endless()),
    "ask and loop" => |(): ()| ask::<Value>(&json!("now")).map(|_| endless()),
    "take everything" => |(): ()| {
        let mut all = Vec::new();
        loop {
            all.push(black_box(vec![1_u8; 1 << 20]));
            if all.is_empty() {
                return Ok(());
            }
        }
    },
    "recursion" => |(): ()| Ok(deeper(1)),
    "panic" => |(): ()| -> Result<(), Error> { panic!("a mistake") },
    "answer long" => |length: usize| Ok("x".repeat(length)),
    "ask long" => |length: usize| ask::<Value>(&"x".repeat(length)),

    // At the hooks. What they get shows in what they answer.
    "title!" => the_title(|title| Ok(format!("{}!", title.title))),
    "title?" => the_title(|title| Ok(format!("{}?", title.title))),
    // Good for one, and wrong for a list.
    "one title" => |_: Vec<Value>| Ok(["only one"]),
    "excerpt" => the_excerpt(|excerpt| Ok(format!("{} ({})", excerpt.excerpt, excerpt.entry.ty))),
    "content" => the_content(|content| {
        let text = serde_json::to_string(&content.page)?.replace("Rye", "Rye & <b>spelt</b>");
        Ok(serde_json::from_str(&text)?)
    }),
    "tab" => document_title(|tab| Ok(format!("{} | {}", tab.title, tab.page.address))),
    "head" => head_tags(|head| {
        let mut tags = head.tags;
        tags.retain(|tag| !matches!(tag, Tag::Property { property, .. } if property == "og:type"));
        tags.push(Tag::Meta { name: "robots".into(), content: "noindex".into() });
        tags.push(Tag::Data { data: json!({ "@type": "Bakery", "name": "</script>" }) });
        Ok(tags)
    }),
    "no head" => head_tags(|_| Ok(Vec::new())),
    // It has the right shape, and may not be there.
    "bad head" => head_tags(|_| {
        Ok(vec![Tag::Link { rel: "stylesheet".into(), href: "https://example.com/a.css".into(), hreflang: None }])
    }),
    "no secrets" => pre_publish_post(|asked| match asked.title.as_str() {
        "Broken" => panic!("a mistake"),
        _ if asked.text.contains("secret") => Ok(Verdict::No(format!("“{}” has a secret in it.", asked.title))),
        _ => Ok(Verdict::Yes),
    }),
    "keep bread" => pre_trash_post(|asked| {
        Ok(if asked.title == "Bread" { Verdict::No("We need bread.".into()) } else { Verdict::Yes })
    }),
    "always no" => |asked: Vec<Value>| {
        Ok(asked.iter().map(|_| Verdict::No("Never.".into())).collect::<Vec<_>>())
    },
    // Fails with what it heard, so that a test can read it. Until the entry is called that.
    "saved" => hooks::save_post(|happened| unless("Heard", &happened)),
    "published" => hooks::publish_post(|happened| unless("Heard", &happened)),
    "unpublished" => hooks::unpublish_post(|happened| unless("Heard", &happened)),
    "trashed" => hooks::trashed_post(|happened| unless("Heard", &happened)),
    "deleted" => hooks::deleted_post(|happened| unless("Heard", &happened)),

    // It says why, so that a test can read the email.
    "never sends" => send_email(|email| Ok(Sent::Refused(format!("{}|{}|{}", email.to, email.subject, email.text)))),

    // Keeps the price of what is live in a table of its own.
    "keep price" => keep_price,

    // For its elements, addresses, pages and tools. Whoever sets them up says what they do.
    "gives" => gives,
    "answers" => |came: Came| match came.field("answer") {
        "" if came.body.starts_with("{\"answer\"") => {
            Ok(serde_json::from_str::<Value>(&came.body)?["answer"].clone())
        }
        "" => Ok(json!({ "json": came })),
        answer => Ok(serde_json::from_str(answer)?),
    },
    "page" => |asked: pages::Beside<pages::Asked>| match asked.what.query.get("show") {
        Some(show) => Ok(serde_json::from_str(show)?),
        None => {
            let said = match asked.what.query.get("question") {
                Some(question) => ask::<Value>(&serde_json::from_str::<Value>(question)?)?.to_string(),
                None => serde_json::to_string(&asked)?,
            };
            Ok(json!({ "parts": [{ "text": said }] }))
        }
    },
    "act" => |done: pages::Beside<pages::Done>| match (done.what.values.get("outcome"), done.what.values.get("question")) {
        (Some(outcome), _) => Ok(serde_json::from_str(outcome)?),
        (None, Some(question)) => {
            Ok(json!({ "says": ask::<Value>(&serde_json::from_str::<Value>(question)?)?.to_string() }))
        }
        _ => Ok(json!({ "says": serde_json::to_string(&done)? })),
    },
    // In the site's API. The body says what to answer, and otherwise it's what came.
    "resource" => |asked: api::Asked| Ok(match &asked.body["answer"] {
        Value::Null => json!({ "status": 200, "body": asked, "total": [41, 5] }),
        answer => answer.clone(),
    }),
    // Writes down that it did.
    "due" => |due: times::Due| Changes::new().insert("done", |row| row.set("name", due.name.as_str()).set("at", due.at)).make(),
    "tool" => |given: Value| match given["question"].as_str() {
        Some(question) => ask::<Value>(&serde_json::from_str::<Value>(question)?),
        None => Ok(given),
    },
}

/// What the site says to the question in the element, and what stands after the `?`.
fn gives(asked: Asked) -> Result<Value, Error> {
    let question = asked.text("question").unwrap_or_default();
    let said = if question.is_empty() {
        Value::Null
    } else if let Some(millis) = question.strip_prefix("work ") {
        work(millis.parse().unwrap_or_default())?
    } else if let Some(title) = question.strip_prefix("about ") {
        let entry = asked.entry.as_ref().and_then(|entry| entry.address.as_deref());
        json!(format!("{title} at {}", entry.unwrap_or("no page")))
    } else {
        ask(&serde_json::from_str::<Value>(question)?)?
    };
    let calls = asked
        .query
        .get("name")
        .or(asked.key.as_ref())
        .map_or("", String::as_str);
    let entry = asked.entry.map(|entry| entry.ty).unwrap_or_default();
    Ok(json!({ "said": said.to_string(), "name": calls, "page": format!("{entry} in {}", asked.language) }))
}

/// Works for so long, by the clock of the site.
fn work(millis: i64) -> Result<Value, Error> {
    let now = || ask::<i64>(&json!({ "ask": "now" }));
    let began = now()?;
    while now()? - began < millis {
        // Not too short, because a call can only ask so often.
        let mut number = 0_u32;
        while black_box(number) < 5_000_000 {
            number += 1;
        }
    }
    Ok(Value::Null)
}

fn unless(title: &str, happened: &Happened) -> Result<(), Error> {
    if happened.title.as_deref() == Some(title) {
        return Ok(());
    }
    Err(Error::new(serde_json::to_string(happened)?))
}

static CALLS: AtomicU32 = AtomicU32::new(0);

fn better(title: &str) -> String {
    title.replace("...", "…")
}

fn endless() -> u64 {
    let mut number = 0_u64;
    while black_box(number) < u64::MAX {
        number += 1;
    }
    number
}

#[allow(unconditional_recursion)] // On purpose.
#[inline(never)]
fn deeper(depth: u64) -> u64 {
    black_box(deeper(black_box(depth) + 1)) + 1
}

fn keep_price(saving: Saving) -> Result<Saved, Error> {
    let row = || table("prices").filter(col("product").is(saving.group.as_str()));
    let Some(live) = saving.after.first() else {
        return Ok(Changes::new().delete(row()).must_change(1).into());
    };
    let price = match live.fields.get("price").and_then(Value::as_f64) {
        _ if live.title == "Broken" => panic!("a mistake"),
        // The site says no to this one.
        _ if live.title == "Too much" => return Ok(Changes::new().insert("others", |row| row).into()),
        #[expect(clippy::cast_possible_truncation)]
        Some(price) => price as i64,
        None => return Ok(Saved::No(format!("it has no price ({})", saving.language))),
    };
    let languages = i64::try_from(saving.after.len())?;
    let is_there = row().count()? == 1;
    Ok(if is_there {
        let set = |row: componentor_plugin_sdk::tables::Set| row.set("price", price).set("languages", languages);
        Changes::new().update(row(), set).must_change(1)
    } else {
        let product = saving.group.as_str();
        Changes::new().insert("prices", |row| {
            row.set("product", product)
                .set("price", price)
                .set("languages", languages)
        })
    }
    .into())
}
