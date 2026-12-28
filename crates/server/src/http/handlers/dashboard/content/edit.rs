//! Writing: a new entry, the page where it's edited, and how it will look.
//!
//! The page holds the entry as the API gives it, and the script on it sends every change to the API. Without
//! scripts it shows what the entry says, and the buttons still work.

use std::collections::BTreeMap;

use componentor_core::access::Action;
use componentor_core::content::{Post, PostStatus, PostType, fields, language, post_type};
use componentor_core::operations::{EntryView, Find, NewEntry, Preview};
use componentor_core::page::Look;
use componentor_core::schema::{Field, FieldType, Fields, Location, MAIN_PICTURE};
use componentor_core::visitors::{Visitors, main_picture};
use componentor_core::{Error, Id, LanguageTag, Timestamp};
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value as Json, json};

use super::super::visit::{Visit, go};
use super::view::When;
use super::{Desk, Names, caller, label_of, list_of, name_of, no, page_of, sent, state, type_for, value};
use crate::address;
use crate::api::ServerHost;
use crate::changes::id;
use crate::config::pictures::Pictures;
use crate::http::handlers::visitors;
use crate::limits::Counted;
use crate::people::{self, Person};

/// The most pages to choose from as the one above.
const PARENTS: u32 = 100;

/// Make a draft, and start writing in it. If this person has one that nothing was ever written in, that one is
/// used, so that pressing the button twice doesn't leave empty drafts behind.
pub async fn create(
    Params(ty): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Some(ty) = type_for(person, &ty).await? else {
        return visit.missing().await;
    };
    let me = caller(person);
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let content = desk.content();
    let sent = sent(&visit.request);
    let language: Option<LanguageTag> = value(&sent, "language").and_then(|tag| tag.parse().ok());
    let wanted = match &language {
        Some(language) => language.clone(),
        None => language::main(&desk.storage).await?,
    };
    let list = list_of(&ty.name);
    let mine = Find {
        post_type: ty.name.clone(),
        status: Some(PostStatus::Draft),
        author: Some(me.user),
        language: Some(wanted),
        limit: Some(5),
        ..Find::default()
    };
    match content.list(&me, &mine).await {
        Ok(found) => {
            for entry in found.entries {
                // Nothing has changed since it was made.
                let is_new = entry.version.to_string() == "1" && entry.title.is_empty() && entry.slug.is_empty();
                if is_new {
                    let entry = content.get(&me, entry.id).await?;
                    if entry.page.is_empty() && entry.fields.is_empty() {
                        return go(&page_of(entry.id));
                    }
                }
            }
        }
        Err(error) => return no(&visit, error, &list).await,
    }
    let new = NewEntry {
        post_type: ty.name.clone(),
        language,
        ..NewEntry::default()
    };
    match content.create(&me, &new).await {
        Ok(entry) => go(&page_of(entry.id)),
        Err(error) => no(&visit, error, &list).await,
    }
}

/// An entry and its type, for a page about it.
pub(super) struct Opened {
    pub entry: EntryView,
    pub ty: PostType,
}

/// The entry in the address, for someone who may see its working copy.
pub(super) async fn open(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    entry: &str,
) -> laravel::Result<Result<Opened, Response>> {
    let Ok(entry) = entry.parse::<Id>() else {
        return Ok(Err(visit.missing().await?));
    };
    match desk.content().get(&caller(person), entry).await {
        Ok(entry) if entry.working_copy => {
            let ty = post_type::find(&desk.storage, &entry.post.post_type).await?;
            Ok(Ok(Opened { entry, ty }))
        }
        Ok(_) => Ok(Err(visit.refused().await?)),
        Err(error) => Ok(Err(no(visit, error, "/dashboard").await?)),
    }
}

/// What someone fills in for a field. `kind` says which part in the template.
#[derive(Debug, Serialize)]
struct Shown {
    name: String,
    label: String,
    help: String,
    required: bool,
    kind: &'static str,
    /// The bounds and the choices, as the input takes them.
    min: Option<f64>,
    max: Option<f64>,
    longest: Option<u64>,
    step: &'static str,
    choices: Vec<(String, String)>,
    value: Json,
    /// `{ "field": …, "is": [ … ] }`, as text for the script.
    show_when: Option<String>,
}

/// The fields that can be filled in here, and the names of the others that hold something.
fn shown(visit: &Visit, schema: &Fields, entry: &EntryView) -> laravel::Result<(Vec<Shown>, Vec<String>)> {
    let (mut can, mut later) = (Vec::new(), Vec::new());
    for field in &schema.0 {
        if field.ty == FieldType::Page {
            continue;
        }
        match control(field, entry.fields.get(&field.name).cloned().unwrap_or_default()) {
            Some(shown) => can.push(Shown {
                label: label_of(visit, field)?,
                ..shown
            }),
            None => later.push(field.label.clone()),
        }
    }
    Ok((can, later))
}

fn control(field: &Field, value: Json) -> Option<Shown> {
    let mut shown = Shown {
        name: field.name.clone(),
        label: field.label.clone(),
        help: field.help.clone(),
        required: field.required,
        kind: "text",
        min: None,
        max: None,
        longest: None,
        step: "any",
        choices: Vec::new(),
        value,
        show_when: field
            .show_when
            .as_ref()
            .map(|when| json!({ "field": when.field, "is": when.is }).to_string()),
    };
    match &field.ty {
        FieldType::Text { multiline, max_length } => {
            shown.kind = if *multiline { "lines" } else { "text" };
            shown.longest = *max_length;
        }
        FieldType::Number { min, max, whole } => {
            shown.kind = "number";
            (shown.min, shown.max) = (*min, *max);
            shown.step = if *whole { "1" } else { "any" };
        }
        FieldType::Date { time } => shown.kind = if *time { "moment" } else { "date" },
        FieldType::Select { choices, multiple } => {
            shown.kind = if *multiple { "several" } else { "one" };
            shown.choices = choices
                .iter()
                .map(|choice| (choice.value.clone(), choice.label.clone()))
                .collect();
        }
        FieldType::TrueFalse => shown.kind = "yes",
        FieldType::Link => shown.kind = "link",
        FieldType::Color => shown.kind = "color",
        FieldType::Image => shown.kind = "image",
        _ => return None,
    }
    Some(shown)
}

/// A page that this one can be under.
#[derive(Debug, Serialize)]
struct Parent {
    id: String,
    title: String,
    address: String,
}

/// The pages above that can be chosen: with an address, in the same language, and not under this one.
async fn parents(
    desk: &Desk,
    person: &Person,
    visitors: &Visitors<'_, Counted>,
    entry: &EntryView,
) -> laravel::Result<Vec<Parent>> {
    let find = Find {
        post_type: entry.post.post_type.clone(),
        language: Some(entry.post.language.clone()),
        limit: Some(PARENTS),
        ..Find::default()
    };
    let mut posts: BTreeMap<Id, Post> = desk
        .content()
        .list(&caller(person), &find)
        .await?
        .entries
        .into_iter()
        .map(|found| (found.id, found.post))
        .collect();
    // The one that is chosen now is there, however old it is.
    if let Some(parent) = entry.parent
        && let Some((post, _)) = componentor_core::content::post::load(&desk.storage, parent).await?
    {
        posts.insert(parent, post);
    }
    let is_under = |post: &Post| {
        let mut above = Some(post.id);
        for _ in 0..=posts.len() {
            match above {
                Some(id) if id == entry.id => return true,
                Some(id) => above = posts.get(&id).and_then(|post| post.parent_id),
                None => break,
            }
        }
        false
    };
    let mut parents = Vec::new();
    for post in posts.values().filter(|post| !is_under(post)) {
        if let Some(address) = visitors.address(post).await? {
            parents.push(Parent {
                id: post.id.to_string(),
                title: post.title.clone(),
                address,
            });
        }
    }
    parents.sort_by(|one, other| one.address.cmp(&other.address));
    Ok(parents)
}

/// Every text that the script on the page can say.
const TEXTS: [&str; 81] = [
    "address-taken",
    "address-taken-now",
    "address-wrong",
    "ai",
    "cant-edit-this",
    "close",
    "field-wrong",
    "format-link",
    "gone-text",
    "heard-change",
    "in-trash-text",
    "is-now",
    "keep",
    "kept",
    "link-goes-to",
    "link-none",
    "link-on",
    "mark-added",
    "mark-by",
    "mark-clash-text",
    "mark-clash-title",
    "mark-link",
    "mark-moved",
    "mark-removed",
    "mark-setting",
    "mark-text",
    "mark-value",
    "may-not-text",
    "may-not-upload",
    "moved-down",
    "moved-up",
    "no-title",
    "not-possible",
    "not-saved",
    "offline-kept",
    "offline-text",
    "offline-title",
    "offline-unkept",
    "overwritten-ai",
    "overwritten-own",
    "overwritten-removed",
    "overwritten-someone",
    "overwritten-text",
    "overwritten-title",
    "picture-is-deleted",
    "picture-gone",
    "picture-moved",
    "picture-not-uploaded",
    "picture-removed",
    "picture-replaced",
    "picture-uploaded",
    "pictures-left-out",
    "pictures-left-out-one",
    "pictures-lost",
    "publish",
    "publish-changes",
    "redo",
    "redone-step",
    "restored-more",
    "restored-text",
    "save-failed-text",
    "saved",
    "saving",
    "sign-in",
    "signed-out-text",
    "stopped-title",
    "style-level",
    "too-long",
    "too-much-text",
    "try-again",
    "undo",
    "undone-by-you",
    "undone-step",
    "upload-broke",
    "value-empty",
    "value-no",
    "value-yes",
    "waiting-for-pictures",
    "was",
    "width-text",
    "width-wide",
];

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
    let Opened { entry, ty } = match open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let schema = fields::of(&desk.storage, &Location::PostType(ty.name.clone())).await?;
    let (fields, later) = shown(&visit, &schema, &entry)?;
    let visitors = Visitors::new(&desk.storage).await?.ok_or(Error::NotFound)?;
    let parents = if ty.hierarchical {
        parents(&desk, person, &visitors, &entry).await?
    } else {
        Vec::new()
    };
    let front = visitors.front(&entry.post.language).unwrap_or_else(|| "/".into());
    let front = front.trim_end_matches('/');
    let base = if ty.name == "page" {
        format!("{front}/")
    } else {
        format!("{front}/{}/", ty.name)
    };
    let live = if entry.post.status == PostStatus::Publish {
        visitors
            .address(&entry.post)
            .await?
            .map(|address| visitors::encoded(&address))
    } else {
        None
    };
    let may = |action| entry.allowed.contains(&action);
    let state = state(entry.post.status, entry.unpublished_changes);
    let mut texts: serde_json::Map<String, Json> = TEXTS
        .iter()
        .map(|name| {
            Ok((
                (*name).to_owned(),
                visit.language.with_gaps(name).map_err(laravel::Error::msg)?.into(),
            ))
        })
        .collect::<laravel::Result<_>>()?;
    let mut one = FluentArgs::new();
    one.set("count", 1);
    texts.insert("review-one".into(), visit.text_with("review-count", &one)?.into());
    let many = visit.language.with_gaps("review-count").map_err(laravel::Error::msg)?;
    texts.insert("review-many".into(), many.into());
    // Whoever may write here may see what AI tools did.
    let marks = match desk.content().marks(&caller(person), entry.id).await {
        Ok(marks) => address::in_marks(marks.to_json()),
        Err(Error::Refused(_)) => json!({ "version": entry.version.to_string(), "marks": [] }),
        Err(error) => return Err(error.into()),
    };
    let mut labels = BTreeMap::new();
    for field in &schema.0 {
        labels.insert(field.name.as_str(), label_of(&visit, field)?);
    }
    let mut names = BTreeMap::new();
    for user in people::list().await? {
        if user.role.as_deref().is_some_and(|role| role != "subscriber") {
            names.insert(id(user.id).to_string(), user.name);
        }
    }
    let author = Names::of(entry.post.author_id).await?;
    let site = config().app.url.trim_end_matches('/').to_owned();
    let language = language::find(&desk.storage, &entry.post.language).await?;
    let limits = config().section::<Pictures>().largest();
    let most = limits / 1_048_576;
    let mut largest = FluentArgs::new();
    largest.set("most", most);
    let uploading = json!({
        "mayUpload": person.access.has("upload_files"),
        "files": {
            "largest": limits, "large": visit.text_with("picture-too-large", &largest)?,
            "other": visit.text("picture-not-one")?, "heic": visit.text("picture-heic")?,
            "failed": visit.text("upload-failed")?,
        },
    });
    let data = data! {
        id => entry.id.to_string(), version => entry.version.to_string(), title => entry.title, slug => entry.slug,
        state, base, site => site.split_once("://").map_or(site.as_str(), |(_, host)| host),
        list => list_of(&ty.name), list_name => name_of(&visit, &ty)?, page => page_of(entry.id), ty => ty.name,
        language => entry.post.language.as_str(),
        language_name => language.map(|(language, _)| language.name),
        only_one_language => language::list(&desk.storage).await?.len() < 2,
        author => entry.post.author_id.map(|id| author.get(id)),
        published => entry.post.published_at.filter(|_| state != "draft").map(|at| When::new(&visit, at)),
        hierarchical => ty.hierarchical, parent => entry.parent.map(|id| id.to_string()), parents,
        fields, later, live,
        in_trash => state == "trash",
        may_edit => may(Action::Edit) && state != "trash",
        may_publish => may(Action::Publish) && state != "trash",
        may_unpublish => may(Action::Unpublish) && entry.post.status.is_live(),
        may_discard => may(Action::Discard) && entry.post.status.is_live(),
        may_trash => may(Action::Trash) && state != "trash",
        may_restore => may(Action::Restore) && state == "trash",
        has_changes => entry.unpublished_changes,
        html => entry.page.to_html(&Look { stop: None, ..Look::plain(&entry.pictures) }),
        for_script => json!({
            "entry": entry.to_json(), "me": id(person.id).to_string(), "names": names, "labels": labels,
            "marks": marks, "texts": texts, "uploading": uploading,
        }),
        may_upload => person.access.has("upload_files"),
        has_main_picture => schema.get(MAIN_PICTURE).is_some(),
    };
    visit.page("content.edit", data).await
}

/// The working copy in the site's own look.
pub async fn preview(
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
    let Opened { entry, .. } = match open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let draft = match desk.content().preview(&caller(person), entry.id).await {
        Ok(draft) => draft,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    in_the_sites_look(&visit, &entry, &draft, ("preview-note", "preview-back")).await
}

/// A working copy that someone may see, as visitors would. `texts` are the names of the line above it, and of the
/// link to the page where it's edited.
pub async fn in_the_sites_look(
    visit: &Visit,
    entry: &EntryView,
    draft: &Preview,
    texts: (&str, &str),
) -> laravel::Result<Response> {
    let now = Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond());
    let html = visitors::preview(visitors::Previewed {
        post: &entry.post,
        title: &draft.title,
        page: &entry.page,
        main_picture: main_picture(&entry.fields),
        pictures: &entry.pictures,
        at: entry.post.published_at.unwrap_or(now),
        note: &visit.text(texts.0)?,
        back: (&visit.text(texts.1)?, &page_of(entry.id)),
        language: visit.language.tag(),
    })
    .await?;
    Ok(html
        .with_headers([("content-type", "text/html; charset=utf-8")])
        .into_response())
}
