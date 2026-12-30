//! What happened to an entry, what each change did, and taking it back.

use std::collections::BTreeMap;

use componentor_core::access::Action;
use componentor_core::content::{PostType, fields, media};
use componentor_core::operations::{Overtaken, Part, Version};
use componentor_core::page::Elements;
use componentor_core::schema::{Fields, Location};
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value as Json, json};

use super::super::visit::{Visit, go};
use super::edit::{Opened, open};
use super::values::{Pointed, Way, said};
use super::view::{When, Who, user_of};
use super::{Desk, Names, caller, label_of, list_of, name_of, no, page_of, sent, value};
use crate::address::{self, Shown};
use crate::api::ServerHost;
use crate::people::Person;

/// The type of a picture on a page.
const PICTURE: &str = "core/picture";
/// How many changes are on one page.
const A_PAGE: usize = 30;

#[derive(Debug)]
#[laravel::query]
pub struct Asked {
    /// The change to show more about.
    change: Option<String>,
    /// How many newer changes to skip.
    skip: Option<usize>,
}

/// One line of the history.
#[derive(Debug, Serialize)]
struct Line {
    change: String,
    who: Who,
    did: String,
    when: When,
    is_open: bool,
    link: String,
    /// What it did, when someone asked.
    parts: Vec<Changed>,
}

/// One thing that a change did.
#[derive(Debug, Serialize)]
struct Changed {
    /// What it's about, such as `Title`.
    name: String,
    /// What happened to it, when it's more than its words: `Added`, `Moved`.
    did: Option<String>,
    /// The words: `same`, `removed` or `added`, and the text.
    words: Vec<(String, String)>,
    /// Of something that is no text: what it was, and what it is.
    was: Option<String>,
    now: Option<String>,
    /// The links that go somewhere else, are new or are gone.
    links: Vec<Link>,
}

/// A link that changed, with the words it's on.
#[derive(Debug, Serialize)]
struct Link {
    text: String,
    was: Option<Shown>,
    now: Option<Shown>,
}

/// Something that two people changed. Both are shown, and the person decides.
#[derive(Debug, Serialize)]
struct Both {
    name: String,
    theirs: String,
    yours: String,
    who: Option<Who>,
    when: Option<When>,
}

pub async fn show(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let asked: Asked = visit.request.query().await?;
    page(&visit, person, &desk, &opened, &asked, None).await
}

async fn page(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    Opened { entry, ty }: &Opened,
    asked: &Asked,
    refused: Option<&Overtaken>,
) -> laravel::Result<Response> {
    let me = caller(person);
    let items = match desk.content().history(&me, entry.id).await {
        Ok(items) => items,
        Err(error) => return no(visit, error, "/dashboard").await,
    };
    let base = format!("{}/history", page_of(entry.id));
    // A change that is asked for is on the page, wherever it is.
    let wanted = asked
        .change
        .as_deref()
        .and_then(|change| items.iter().position(|item| item.change.to_string() == change));
    let skip = asked
        .skip
        .or_else(|| wanted.map(|at| at / A_PAGE * A_PAGE))
        .unwrap_or_default()
        .min(items.len());
    let clashes = refused.map(|refused| refused.clashes.as_slice()).unwrap_or_default();
    let people = items.iter().skip(skip).take(A_PAGE).map(|item| &item.by);
    let people = people.chain(clashes.iter().filter_map(|clash| clash.by.as_ref()));
    let names = Names::of(people.filter_map(user_of)).await?;
    let said: Vec<&Json> = clashes.iter().flat_map(|clash| [&clash.theirs, &clash.yours]).collect();
    let in_fields: Vec<(Json, &Json)> = clashes
        .iter()
        .flat_map(|clash| {
            [
                (clash.part.to_json(), &clash.theirs),
                (clash.part.to_json(), &clash.yours),
            ]
        })
        .collect();
    let labels = Labels::of(desk, ty).await?.with_pictures(desk, said).await?;
    let labels = labels
        .with_names(
            visit,
            person,
            desk,
            in_fields.iter().map(|(part, value)| (part, *value)),
        )
        .await?;

    let mut lines = Vec::new();
    for (index, item) in items.iter().enumerate().skip(skip).take(A_PAGE) {
        let is_open = wanted == Some(index);
        let link = if is_open {
            format!("{base}?skip={skip}")
        } else {
            format!("{base}?skip={skip}&change={0}#change-{0}", item.change)
        };
        lines.push(Line {
            change: item.change.to_string(),
            who: names.who(visit, person, &item.by),
            did: did(visit, item.action.as_deref())?,
            when: When::new(visit, item.at),
            is_open,
            link,
            parts: match items.get(index + 1) {
                Some(before) if is_open => {
                    changed(
                        visit,
                        desk,
                        person,
                        entry.id,
                        (before.version, item.version),
                        labels.clone(),
                    )
                    .await?
                }
                _ => Vec::new(),
            },
        });
    }
    let both = clashes
        .iter()
        .map(|clash| {
            Ok(Both {
                name: labels.part(visit, &clash.part)?,
                theirs: labels.text(visit, &clash.part, &clash.theirs)?,
                yours: labels.text(visit, &clash.part, &clash.yours)?,
                who: clash.by.as_ref().map(|actor| names.who(visit, person, actor)),
                when: clash.at.map(|at| When::new(visit, at)),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let failed = refused.is_some();
    let data = data! {
        list => list_of(&ty.name), list_name => name_of(visit, ty)?, page => page_of(entry.id), base,
        title => entry.title, lines, both, was_refused => failed,
        may_undo => entry.allowed.contains(&Action::Edit),
        newer => (skip > 0).then(|| format!("{base}?skip={}", skip.saturating_sub(A_PAGE))),
        older => (items.len() > skip + A_PAGE).then(|| format!("{base}?skip={}", skip + A_PAGE)),
    };
    let page = visit.page("content.history", data).await?;
    Ok(if failed {
        page.with_status(StatusCode::CONFLICT)
    } else {
        page
    })
}

/// What a change is called in lists.
pub fn did(visit: &Visit, action: Option<&str>) -> laravel::Result<String> {
    let name = action.unwrap_or("follow");
    // Changes from elsewhere can have other names. The last word is theirs then.
    visit
        .text(&format!("history-{name}"))
        .or_else(|_| visit.text("history-edit"))
}

/// What differs between two versions, as the page shows it.
async fn changed(
    visit: &Visit,
    desk: &Desk,
    person: &Person,
    entry: Id,
    (from, to): (Version, Version),
    labels: Labels,
) -> laravel::Result<Vec<Changed>> {
    let found = desk.content().compare(&caller(person), entry, from, to).await?;
    let labels = labels.with_pictures(desk, vec![&found]).await?;
    let in_fields = found["parts"].as_array().into_iter().flatten();
    let labels = labels
        .with_names(
            visit,
            person,
            desk,
            in_fields.flat_map(|part| [(part, &part["was"]), (part, &part["now"])]),
        )
        .await?;
    let mut parts = Vec::new();
    let status = &found["status"];
    if status["was"] != status["now"] {
        let name = |side: &str| {
            let status = status[side].as_str().and_then(|status| status.parse().ok());
            let state = status.map_or("draft", |status| super::state(status, false));
            visit.text(&format!("status-{state}"))
        };
        parts.push(Changed {
            name: visit.text("column-status")?,
            did: None,
            words: Vec::new(),
            was: Some(name("was")?),
            now: Some(name("now")?),
            links: Vec::new(),
        });
    }
    for part in found["parts"].as_array().into_iter().flatten() {
        let name = labels.named(visit, part)?;
        // Only that they stand in another order. The ids of rows say nothing to people.
        if part["part"] == "order" {
            parts.push(Changed {
                name,
                did: Some(visit.text("part-order")?),
                words: Vec::new(),
                was: None,
                now: None,
                links: Vec::new(),
            });
            continue;
        }
        let (was, now) = (
            labels.value_of(visit, part, &part["was"])?,
            labels.value_of(visit, part, &part["now"])?,
        );
        let place = part["field"].as_str().unwrap_or_default();
        if Way::to(&labels.fields.0, place).is_row && (part["was"].is_null() || part["now"].is_null()) {
            let (did, what, text) = match part["was"].is_null() {
                true => ("part-added", "added", now),
                false => ("part-removed", "removed", was),
            };
            parts.push(Changed {
                name,
                did: Some(visit.text(did)?),
                words: vec![(what.into(), text)],
                was: None,
                now: None,
                links: Vec::new(),
            });
            continue;
        }
        parts.push(Changed {
            name,
            did: None,
            words: Vec::new(),
            was: Some(was),
            now: Some(now),
            links: Vec::new(),
        });
    }
    for block in found["blocks"].as_array().into_iter().flatten() {
        parts.push(labels.block(visit, block)?);
    }
    Ok(parts)
}

/// What the parts of an entry are called.
#[derive(Clone)]
struct Labels {
    ty: PostType,
    fields: Fields,
    elements: Elements,
    pictures: BTreeMap<String, String>,
    /// What fields point at, by its id.
    names: BTreeMap<String, String>,
}

impl Labels {
    async fn of(desk: &Desk, ty: &PostType) -> laravel::Result<Self> {
        let fields = fields::of(&desk.storage, &Location::PostType(ty.name.clone())).await?;
        Ok(Self {
            ty: ty.clone(),
            fields,
            elements: desk.elements().clone(),
            pictures: BTreeMap::new(),
            names: BTreeMap::new(),
        })
    }

    /// It also knows the names of the pictures in `values`, wherever they are in them.
    async fn with_pictures(mut self, desk: &Desk, values: Vec<&Json>) -> laravel::Result<Self> {
        fn collect(value: &Json, ids: &mut Vec<Id>) {
            match value {
                Json::Object(object) => {
                    if object.get("what").and_then(Json::as_str) == Some("setting:picture") {
                        let sides = ["was", "now"].into_iter().filter_map(|side| object.get(side));
                        ids.extend(sides.filter_map(Json::as_str).filter_map(|id| id.parse::<Id>().ok()));
                    }
                    let picture = object.get("picture").and_then(Json::as_str);
                    ids.extend(picture.and_then(|id| id.parse::<Id>().ok()));
                    object.values().for_each(|value| collect(value, ids));
                }
                Json::Array(list) => list.iter().for_each(|value| collect(value, ids)),
                _ => {}
            }
        }
        let mut ids = Vec::new();
        values.into_iter().for_each(|value| collect(value, &mut ids));
        if !ids.is_empty() {
            let pictures = media::with_ids(&desk.storage, ids.iter().copied()).await?;
            let names = ids
                .iter()
                .filter_map(|id| Some((id.to_string(), pictures.get(*id)?.name.clone())));
            self.pictures.extend(names);
        }
        Ok(self)
    }

    /// A picture by its name, with what is said about it here. `said` has that in the page and in a field alike.
    fn picture(&self, visit: &Visit, said: &Json) -> laravel::Result<String> {
        let name = match said["picture"].as_str().and_then(|id| self.pictures.get(id)) {
            Some(name) => name.clone(),
            None => visit.text("history-picture-unnamed")?,
        };
        let mut parts = vec![name];
        let texts = [("description", "description"), ("caption", "caption")];
        for (key, label) in texts {
            if let Some(text) = said[key].as_str().filter(|text| !text.is_empty()) {
                parts.push(format!("{}: {text}", visit.text(label)?));
            }
        }
        if said["decorative"] == true {
            parts.push(visit.text("only-decoration")?);
        }
        if said["only_shared"] == true {
            parts.push(visit.text("picture-only-shared")?);
        }
        Ok(parts.join("\n"))
    }

    /// Something that is said about a picture on the page: what it's called, and what it was and is.
    fn setting(&self, visit: &Visit, setting: &str, block: &Json) -> laravel::Result<Option<Changed>> {
        let label = match setting {
            "picture" => "history-picture-changed",
            "description" => "description",
            "decorative" => "only-decoration",
            "caption" => "caption",
            "width" => "history-picture-width",
            _ => return Ok(None),
        };
        let side = |side: &str| match (setting, &block[side]) {
            ("picture", id) => self.picture(visit, &json!({ "picture": id })),
            ("width", width) if width == "wide" => visit.text("width-wide"),
            ("width", _) => visit.text("width-text"),
            (_, value) => self.value(visit, value),
        };
        Ok(Some(Changed {
            name: visit.text("picture")?,
            did: Some(visit.text(label)?),
            words: Vec::new(),
            was: Some(side("was")?),
            now: Some(side("now")?),
            links: Vec::new(),
        }))
    }

    /// It also knows what the fields in these parts point at.
    async fn with_names(
        mut self,
        visit: &Visit,
        person: &Person,
        desk: &Desk,
        values: impl Iterator<Item = (&Json, &Json)>,
    ) -> laravel::Result<Self> {
        let mut pointed = Pointed::default();
        for (part, value) in values.filter(|(part, _)| part["part"] == "field") {
            let way = Way::to(&self.fields.0, part["field"].as_str().unwrap_or_default());
            if let Some(field) = way.field().filter(|_| way.in_picture.is_none()) {
                pointed.look(field, value, way.is_row);
            }
        }
        let files = media::with_ids(&desk.storage, pointed.files.iter().copied()).await?;
        let named = pointed
            .files
            .iter()
            .filter_map(|id| Some((id.to_string(), files.get(*id)?.name.clone())));
        self.names.extend(named);
        self.names.extend(pointed.names(visit, person, desk).await?);
        Ok(self)
    }

    /// What a part is called, given as in the API. One inside others has what it's in before it.
    fn named(&self, visit: &Visit, part: &Json) -> laravel::Result<String> {
        Ok(
            match (part["part"].as_str().unwrap_or_default(), part["field"].as_str()) {
                ("field" | "order", Some(place)) => {
                    let name = place.split('.').next().unwrap_or_default();
                    let mut names = vec![match self.fields.get(name) {
                        Some(field) => label_of(visit, &self.ty, field)?,
                        None => name.to_owned(),
                    }];
                    let way = Way::to(&self.fields.0, place);
                    names.extend(way.labels().map(str::to_owned));
                    match way.in_picture {
                        Some("description") => names.push(visit.text("description")?),
                        Some("decorative") => names.push(visit.text("only-decoration")?),
                        _ => {}
                    }
                    names.join(", ")
                }
                ("title", _) => visit.text("column-title")?,
                ("slug", _) => visit.text("address")?,
                ("parent", _) => visit.text("parent-page")?,
                _ => visit.text("column-status")?,
            },
        )
    }

    fn part(&self, visit: &Visit, part: &Part) -> laravel::Result<String> {
        match part {
            Part::Block(..) => visit.text("part-block"),
            _ => self.named(visit, &part.to_json()),
        }
    }

    /// What a value of this part says.
    fn value_of(&self, visit: &Visit, part: &Json, value: &Json) -> laravel::Result<String> {
        let way = Way::to(&self.fields.0, part["field"].as_str().unwrap_or_default());
        let simple = |value: &Json| self.value(visit, value);
        match way
            .field()
            .filter(|_| part["part"] == "field" && way.in_picture.is_none())
        {
            Some(field) => said(visit, &self.names, &simple, field, value, way.is_row),
            None => simple(value),
        }
    }

    /// A value of one side of a clash.
    fn text(&self, visit: &Visit, part: &Part, value: &Json) -> laravel::Result<String> {
        match part {
            Part::Block(..) if value["type"] == PICTURE => self.picture(visit, &value["props"]),
            Part::Block(..) if value.is_object() => {
                let text = texts_in(value);
                if text.is_empty() {
                    visit.text("value-empty")
                } else {
                    Ok(text)
                }
            }
            Part::Block(..) if value.is_null() => visit.text("value-not-there"),
            Part::Order(_) => visit.text("part-order"),
            _ => self.value_of(visit, &part.to_json(), value),
        }
    }

    fn value(&self, visit: &Visit, value: &Json) -> laravel::Result<String> {
        Ok(match value {
            Json::Null => visit.text("value-empty")?,
            Json::String(text) if text.is_empty() => visit.text("value-empty")?,
            Json::String(text) => text.clone(),
            Json::Bool(true) => visit.text("value-yes")?,
            Json::Bool(false) => visit.text("value-no")?,
            Json::Array(list) if list.iter().all(Json::is_string) => {
                let list: Vec<_> = list.iter().filter_map(Json::as_str).collect();
                list.join(", ")
            }
            // Where a template is used.
            Json::Array(rules) if rules.iter().all(|rule| rule["does"].is_string()) => rules_in_words(visit, rules)?,
            Json::Object(image) if image.contains_key("picture") => self.picture(visit, value)?,
            Json::Object(link) if link.contains_key("url") => {
                let part = |name: &str| link.get(name).and_then(Json::as_str).unwrap_or_default();
                format!("{} {}", part("text"), address::plain(part("url")))
                    .trim()
                    .to_owned()
            }
            other => other.to_string(),
        })
    }

    fn block(&self, visit: &Visit, block: &Json) -> laravel::Result<Changed> {
        let what = block["what"].as_str().unwrap_or_default();
        if let Some(setting) = what.strip_prefix("setting:")
            && let Some(changed) = self.setting(visit, setting, block)?
        {
            return Ok(changed);
        }
        let is = |side: &str| {
            if block[side]["type"] == PICTURE {
                self.picture(visit, &block[side]["props"])
            } else {
                Ok(texts_in(&block[side]))
            }
        };
        let kind = match what {
            "added" => block["now"]["type"].as_str(),
            "removed" => block["was"]["type"].as_str(),
            _ => None,
        };
        let name = match kind {
            Some("core/heading") => "style-heading",
            Some("core/list" | "core/list-item") => "format-list",
            Some("core/quote") => "format-quote",
            Some(PICTURE) => "picture",
            _ => "part-block",
        };
        let known = match name {
            "part-block" => kind.and_then(|kind| self.elements.name_of(kind, visit.language.tag())),
            _ => None,
        };
        let mut changed = Changed {
            name: known.map_or_else(|| visit.text(name), |name| Ok(name.to_owned()))?,
            did: None,
            words: Vec::new(),
            was: None,
            now: None,
            links: links_in(block),
        };
        match what {
            "added" => {
                changed.did = Some(visit.text("part-added")?);
                changed.words = vec![("added".into(), is("now")?)];
            }
            "removed" => {
                changed.did = Some(visit.text("part-removed")?);
                changed.words = vec![("removed".into(), is("was")?)];
            }
            "moved" => changed.did = Some(visit.text("part-moved")?),
            "text" => {
                changed.words = block["words"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|word| Some((word["what"].as_str()?.to_owned(), word["text"].as_str()?.to_owned())))
                    .collect();
                if changed.words.iter().all(|(what, _)| what == "same") {
                    let name = if changed.links.is_empty() {
                        "part-marks"
                    } else {
                        "part-links"
                    };
                    changed.did = Some(visit.text(name)?);
                }
            }
            _ => changed.did = Some(visit.text("part-style")?),
        }
        changed.words.retain(|(_, text)| !text.is_empty());
        Ok(changed)
    }
}

/// The links that a change of an element changed.
fn links_in(block: &Json) -> Vec<Link> {
    let links = block["links"].as_array().into_iter().flatten();
    let shown = |link: &Json, side: &str| link[side].as_str().map(Shown::of);
    links
        .map(|link| Link {
            text: link["text"].as_str().unwrap_or_default().to_owned(),
            was: shown(link, "was"),
            now: shown(link, "now"),
        })
        .collect()
}

/// Every text in an element and what is inside it, or in one part of it.
fn texts_in(value: &Json) -> String {
    fn collect(value: &Json, found: &mut Vec<String>) {
        let text = value.pointer("/props/text").or_else(|| value.get("text"));
        found.extend(
            text.and_then(Json::as_str)
                .map(str::to_owned)
                .filter(|text| !text.is_empty()),
        );
        for slot in value["slots"].as_object().into_iter().flat_map(|slots| slots.values()) {
            for child in slot.as_array().into_iter().flatten() {
                collect(child, found);
            }
        }
    }
    let mut found = Vec::new();
    collect(value, &mut found);
    found.join("\n")
}

/// Take back one change, or everything that was done in the same sitting.
pub async fn undo(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let Some(change) = value(&sent, "change").and_then(|change| change.parse::<Id>().ok()) else {
        return visit.missing().await;
    };
    let me = caller(person);
    let result = if value(&sent, "all").is_some() {
        desk.content().undo_session(&me, change).await.map(drop)
    } else {
        desk.content().undo(&me, opened.entry.id, change).await.map(drop)
    };
    let back = format!("{}/history", page_of(opened.entry.id));
    match result {
        Ok(()) => {
            visit.say("undone")?;
            go(&back)
        }
        Err(Error::Overtaken(overtaken)) => {
            let asked = Asked {
                change: None,
                skip: None,
            };
            page(&visit, person, &desk, &opened, &asked, Some(&overtaken)).await
        }
        Err(error) => no(&visit, error, &back).await,
    }
}

/// Where a template is used, without looking up what each page is called.
fn rules_in_words(visit: &Visit, rules: &[Json]) -> laravel::Result<String> {
    let mut words = Vec::new();
    for rule in rules {
        let of = rule["of"].as_str().unwrap_or_default();
        let place = match (rule["what"].as_str().unwrap_or_default(), of) {
            ("type", "post") => visit.text("menu-posts")?,
            ("type", "page") => visit.text("menu-pages")?,
            ("site", _) => visit.text("place-site")?,
            ("front", _) => visit.text("place-front")?,
            ("not_found", _) => visit.text("place-not-found")?,
            ("entry", _) => visit.text("place-one")?,
            _ => of.to_owned(),
        };
        words.push(if rule["does"] == "hide" {
            visit.text_with("place-left-out", &FluentArgs::from_iter([("place", place)]))?
        } else {
            place
        });
    }
    Ok(words.join(", "))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::texts_in;

    #[test]
    fn the_text_of_an_element_has_what_is_inside_it() {
        let list = json!({ "type": "core/list", "props": {}, "slots": { "default": [
            { "type": "core/list-item", "props": { "text": "one" } },
            { "type": "core/list-item", "props": { "text": "" } },
            { "type": "core/list-item", "props": { "text": "two" } },
        ] } });
        assert_eq!(texts_in(&list), "one\ntwo");
        assert_eq!(texts_in(&json!({ "text": "words", "marks": [] })), "words");
        assert_eq!(texts_in(&json!(null)), "");
    }
}
