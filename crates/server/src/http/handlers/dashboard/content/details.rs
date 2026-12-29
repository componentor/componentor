//! What is known about an entry besides its text, for both places where one is made: its status, address and fields, what AI
//! tools changed in it, and what this person may do with it.

use std::collections::BTreeMap;

use componentor_core::access::Action;
use componentor_core::content::template::{self, Part};
use componentor_core::content::{Post, PostStatus, PostType, fields, language};
use componentor_core::operations::{EntryView, Find};
use componentor_core::page::Look;
use componentor_core::schema::{Field, FieldType, Fields, Location, MAIN_PICTURE};
use componentor_core::visitors::{Visitors, description_of};
use componentor_core::{Error, Id};
use laravel::config::config;
use laravel::prelude::*;
use laravel::view::ViewData;
use serde::Serialize;
use serde_json::{Value as Json, json};

use super::super::visit::Visit;
use super::edit::Opened;
use super::view::When;
use super::{Desk, Names, caller, front, label_of, list_of, name_of, page_of, search_text, state};
use crate::address;
use crate::http::handlers::visitors;
use crate::limits::Counted;
use crate::people::Person;
use crate::site;

/// The most pages to choose from as the one above.
const PARENTS: u32 = 100;

/// What both places show beside the text.
pub(in super::super) struct Details {
    /// For the template, `content/details.html` and what is around it.
    pub for_page: ViewData,
    /// The people that the entry's history is about.
    pub names: Names,
    /// What each field is called, also those that can't be filled in here.
    pub labels: BTreeMap<String, String>,
    /// What AI tools changed since a person last kept it.
    pub marks: Json,
}

impl Details {
    /// The answer instead, when somebody has deleted the entry since it was opened.
    pub async fn of(
        visit: &Visit,
        person: &Person,
        desk: &Desk,
        opened: &Opened,
    ) -> laravel::Result<Result<Self, Response>> {
        let Opened { entry, ty } = opened;
        let schema = fields::of(&desk.storage, &Location::PostType(ty.name.clone())).await?;
        let (fields, later) = shown(visit, ty, &schema, entry)?;
        let (for_search, fields): (Vec<_>, Vec<_>) = fields.into_iter().partition(|field| field.is_for_search);
        let visitors = Visitors::new(&desk.storage, desk.elements().clone())
            .await?
            .ok_or(Error::NotFound)?;
        let parents = if ty.hierarchical {
            parents(desk, person, &visitors, entry).await?
        } else {
            Vec::new()
        };
        let start = visitors.front(&entry.post.language).unwrap_or_else(|| "/".into());
        let start = start.trim_end_matches('/');
        let base = if ty.name == "page" {
            format!("{start}/")
        } else {
            format!("{start}/{}/", ty.name)
        };
        let live = if entry.post.status == PostStatus::Publish {
            visitors
                .address(&entry.post)
                .await?
                .map(|address| visitors::encoded(&address))
        } else {
            None
        };
        // Whoever may write here may see what AI tools did.
        let marks = match desk.content().marks(&caller(person), entry.id).await {
            Ok(marks) => address::in_marks(marks.to_json()),
            Err(Error::Refused(_)) => json!({ "version": entry.version.to_string(), "marks": [] }),
            Err(Error::NotFound) => return Ok(Err(visit.missing().await?)),
            Err(error) => return Err(error.into()),
        };
        let front = front::About::of(&visitors, person, entry).await?;
        let mut labels = BTreeMap::new();
        for field in &schema.0 {
            labels.insert(field.name.clone(), label_of(visit, ty, field)?);
        }
        let names = Names::around(desk, person, entry).await?;
        let author = Names::of(entry.post.author_id).await?;
        let whole = config().app.url.trim_end_matches('/').to_owned();
        let language = language::find(&desk.storage, &entry.post.language).await?;
        let may = |action| entry.allowed.contains(&action);
        let state = state(entry.post.status, entry.unpublished_changes);
        let is_in_trash = entry.post.status == PostStatus::Trash;
        let for_page = data! {
            id => entry.id.to_string(), version => entry.version.to_string(), title => entry.title, slug => entry.slug,
            state, base, site => whole.split_once("://").map_or(whole.as_str(), |(_, host)| host),
            list => list_of(&ty.name), list_name => name_of(visit, ty)?, page => page_of(entry.id), ty => ty.name,
            language => entry.post.language.as_str(),
            language_name => language.map(|(language, _)| language.name),
            only_one_language => language::list(&desk.storage).await?.len() < 2,
            author => entry.post.author_id.map(|id| author.get(id)),
            published => entry.post.published_at.filter(|_| state != "draft").map(|at| When::new(visit, at)),
            hierarchical => ty.hierarchical, parent => entry.parent.map(|id| id.to_string()), parents,
            fields, for_search, later, live, front, start => description_of(&entry.page), site_title => site::title().await?,
            site_is_hidden => visitors.search().hidden, site_about => visitors.search().description(&entry.post.language),
            in_trash => is_in_trash,
            may_edit => opened.can_be_changed(),
            may_publish => may(Action::Publish) && !is_in_trash,
            may_unpublish => may(Action::Unpublish) && entry.post.status.is_live(),
            may_discard => may(Action::Discard) && entry.post.status.is_live(),
            may_trash => may(Action::Trash) && !is_in_trash,
            may_restore => may(Action::Restore) && is_in_trash,
            has_changes => entry.unpublished_changes,
            html => entry.page.to_html(&Look { stop: None, icons: &entry.icons, ..Look::plain(&entry.pictures) }),
            may_upload => person.access.has("upload_files"),
            examples => entry.page.elements().filter_map(|element| element.example()).collect::<Vec<_>>(),
            has_main_picture => schema.get(MAIN_PICTURE).is_some(),
        };
        Ok(Ok(Self {
            for_page,
            names,
            labels,
            marks,
        }))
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
    /// Whether it's what we ask about search engines, on every site.
    is_for_search: bool,
    /// `{ "field": …, "is": [ … ] }`, as text for the script.
    show_when: Option<String>,
}

/// The fields that can be filled in here, and the names of the others that hold something.
fn shown(
    visit: &Visit,
    ty: &PostType,
    schema: &Fields,
    entry: &EntryView,
) -> laravel::Result<(Vec<Shown>, Vec<String>)> {
    let (mut can, mut later) = (Vec::new(), Vec::new());
    for field in &schema.0 {
        // Only a header can stay at the top.
        let is_for_others =
            ty.name == template::TYPE && field.name == template::STAYS && Part::of(&entry.fields) != Some(Part::Header);
        if field.ty == FieldType::Page || is_for_others {
            continue;
        }
        let is_of_template = |name: &str| ty.name == template::TYPE && field.name == name;
        match control(
            field,
            entry.fields.get(&field.name).cloned().unwrap_or_default(),
            is_of_template(template::WHERE),
        ) {
            Some(shown) => can.push(match search_text(field) {
                Some(name) => Shown {
                    label: visit.text(name)?,
                    help: visit.text(&format!("{name}-help"))?,
                    is_for_search: true,
                    ..shown
                },
                None => Shown {
                    label: label_of(visit, ty, field)?,
                    help: if is_of_template(template::STAYS) {
                        visit.text("template-stays-help")?
                    } else {
                        shown.help.clone()
                    },
                    ..shown
                },
            }),
            None => later.push(field.label.clone()),
        }
    }
    Ok((can, later))
}

fn control(field: &Field, value: Json, is_where: bool) -> Option<Shown> {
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
        is_for_search: false,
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
        // Of what has rows, only where a template is used can be filled in here yet.
        FieldType::Repeater { .. } if is_where => shown.kind = "where",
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
        if let Some(address) = visitors.own_address(post).await? {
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
