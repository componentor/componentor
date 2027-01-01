//! Writing: a new entry, the page where it's edited, and how it will look. What is built, such as a page, goes on in
//! [`building`](super::super::building), and is only read here.
//!
//! The page holds the entry as the API gives it, and the script on it sends every change to the API. Without
//! scripts it shows what the entry says, and the buttons still work.

use componentor_core::access::Action;
use componentor_core::content::menu::Viewer;
use componentor_core::content::post_type::{self, Editor};
use componentor_core::content::template::Part;
use componentor_core::content::{PostStatus, PostType, language};
use componentor_core::operations::{EntryView, Find, NewEntry, Preview};
use componentor_core::visitors::top_picture;
use componentor_core::{Id, LanguageTag, Timestamp};
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use serde_json::{Value as Json, json};

#[cfg(unix)]
use super::super::plugins::panel;
use super::super::visit::{Visit, go};
use super::details::Details;
use super::{Desk, build_of, caller, list_of, no, page_of, sent, type_for, value};
use crate::api::ServerHost;
use crate::changes::id;
use crate::config::pictures::Pictures;
use crate::http::handlers::visitors;
use crate::people::Person;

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
pub(in super::super) struct Opened {
    pub entry: EntryView,
    pub ty: PostType,
}

impl Opened {
    /// Whether the person who asked may change it, and it isn't in the trash.
    pub fn can_be_changed(&self) -> bool {
        self.entry.allowed.contains(&Action::Edit) && self.entry.post.status != PostStatus::Trash
    }
}

/// The entry in the address, for someone who may see its working copy.
pub(in super::super) async fn open(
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

/// Every text that the script on the page can say.
const TEXTS: [&str; 88] = [
    "address-taken",
    "address-taken-now",
    "address-wrong",
    "ai",
    "built-button",
    "built-heading",
    "built-item",
    "built-link",
    "built-part",
    "built-text",
    "cant-edit-this",
    "close",
    "color-wrong",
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
    "mark-by-in-browser",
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
    "no-title",
    "not-possible",
    "not-saved",
    "offline-kept",
    "offline-text",
    "offline-title",
    "offline-unkept",
    "overwritten-ai",
    "overwritten-own",
    "stranded-title",
    "stranded-text",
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
    "restored-text",
    "save-failed-text",
    "saved",
    "saving",
    "sign-in",
    "signed-out-text",
    "other-person-text",
    "stopped-title",
    "too-long",
    "too-much-text",
    "disk-full-title",
    "disk-full-kept",
    "try-again",
    "undo",
    "undone-by-you",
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
    let opened = match open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    if opened.ty.editor == Editor::Builds && opened.can_be_changed() {
        return go(&visit.with_query(&build_of(opened.entry.id)));
    }
    #[cfg(unix)]
    let panel = panel::of(&visit, &opened.entry, None).await?;
    #[cfg(not(unix))]
    let panel = Json::Null;
    draw(&visit, person, &desk, &opened, panel).await
}

/// The page, with what a plugin has beside the entry.
pub(in super::super) async fn draw(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    opened: &Opened,
    panel: Json,
) -> laravel::Result<Response> {
    let details = match Details::of(visit, person, desk, opened).await? {
        Ok(details) => details,
        Err(response) => return Ok(response),
    };
    let mut texts = texts(visit, TEXTS.into_iter().chain(ROW_TEXTS))?;
    texts.extend(review_texts(visit)?);
    let uploading = json!({ "mayUpload": person.access.has("upload_files"), "files": files(visit)? });
    let mut data = details.for_page;
    data.insert("panel", panel);
    data.insert(
        "for_script",
        json!({
            "entry": opened.entry.to_json(), "me": id(person.id).to_string(), "names": details.names.for_script(visit), "labels": details.labels,
            "marks": details.marks, "texts": texts, "uploading": uploading,
        }),
    );
    visit.page("content.edit", data).await
}

/// These texts, for a script.
pub(in super::super) fn texts(
    visit: &Visit,
    names: impl IntoIterator<Item = &'static str>,
) -> laravel::Result<serde_json::Map<String, Json>> {
    let text = |name| visit.language.with_gaps(name).map_err(laravel::Error::msg);
    names
        .into_iter()
        .map(|name| Ok((name.to_owned(), text(name)?.into())))
        .collect()
}

/// What the scripts of the fields that hold rows, and of those for a text with formatting, can say.
pub(in super::super) const ROW_TEXTS: [&str; 26] = [
    "leads-list",
    "moved-down",
    "moved-up",
    "redone-step",
    "row-at",
    "row-copied",
    "row-decoration",
    "row-empty",
    "row-file",
    "row-gone",
    "row-lands-after",
    "row-lands-first",
    "row-lands-nowhere",
    "row-move",
    "row-not-sent",
    "row-number",
    "row-picture-gone",
    "row-pointed-gone",
    "row-sending",
    "row-undescribed",
    "row-wrong",
    "rows-fold",
    "rows-open",
    "style-level",
    "undo-clashed",
    "undone-step",
];

/// How many changes of AI tools there are to look at.
pub(in super::super) fn review_texts(visit: &Visit) -> laravel::Result<[(String, Json); 2]> {
    let mut one = FluentArgs::new();
    one.set("count", 1);
    let many = visit.language.with_gaps("review-count").map_err(laravel::Error::msg)?;
    Ok([
        ("review-one".into(), visit.text_with("review-count", &one)?.into()),
        ("review-many".into(), many.into()),
    ])
}

/// What a picture can be, and what to say about a file that can't.
pub(in super::super) fn files(visit: &Visit) -> laravel::Result<Json> {
    let largest = config().section::<Pictures>().largest();
    let mut most = FluentArgs::new();
    most.set("most", largest / 1_048_576);
    Ok(json!({
        "largest": largest, "large": visit.text_with("picture-too-large", &most)?,
        "other": visit.text("picture-not-one")?, "heic": visit.text("picture-heic")?, "failed": visit.text("upload-failed")?,
    }))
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
    if let Some(part) = Part::of(&entry.fields) {
        let previewed = visitors::PreviewedAround {
            draft: visitors::Draft::Part(visitors::PreviewedPart {
                part,
                page: &entry.page,
                pictures: &entry.pictures,
                icons: &entry.icons,
                fields: &entry.fields,
            }),
            tag: &entry.post.language,
            note: &visit.text("template-preview-note")?,
            back: (&visit.text(texts.1)?, &page_of(entry.id)),
            language: visit.language.tag(),
            viewer: &Viewer::Visitor,
            viewers: &[],
            seen_by: "",
        };
        let page = visitors::preview_around(previewed, entry.page.set().clone()).await?;
        return Ok(page.for_preview());
    }
    let now = Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond());
    let mut note = visit.text(texts.0)?;
    if visitors::Changed::on(&visit.request).may_change_entries() {
        note = format!("{note} {}", visit.text("preview-plugins")?);
    }
    let page = visitors::preview(visitors::Previewed {
        post: &entry.post,
        title: &draft.title,
        fields: &entry.fields,
        page: &entry.page,
        picture: top_picture(&entry.fields),
        pictures: &entry.pictures,
        icons: &entry.icons,
        at: entry.post.published_at.unwrap_or(now),
        note: &note,
        back: (&visit.text(texts.1)?, &page_of(entry.id)),
        language: visit.language.tag(),
    })
    .await?;
    Ok(page.for_preview())
}
