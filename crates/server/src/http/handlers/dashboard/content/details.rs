//! What is known about an entry besides its text, for both places where one is made: its status, address and fields, what AI
//! tools changed in it, and what this person may do with it.

use std::collections::BTreeMap;

use componentor_core::access::Action;
use componentor_core::content::template::{self, Part};
use componentor_core::content::{Post, PostStatus, PostType, fields, language};
use componentor_core::operations::{EntryView, Find};
use componentor_core::page::Look;
use componentor_core::schema::{Field, FieldType, Fields, Layout, Location, MAIN_PICTURE, Target};
use componentor_core::visitors::{Visitors, called, description_of};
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
#[cfg(unix)]
use crate::plugins;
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
        #[cfg_attr(not(unix), expect(unused_mut, reason = "only plugins change it"))]
        let mut schema = fields::of(&desk.storage, &Location::PostType(ty.name.clone())).await?;
        #[cfg(unix)]
        plugins::types::translate(
            &plugins::of(&visit.request),
            &ty.name,
            visit.language.tag(),
            &mut schema,
        );
        let (fields, later) = shown(visit, ty, &schema, entry)?;
        let (for_search, fields): (Vec<_>, Vec<_>) = fields.into_iter().partition(|field| field.is_for_search);
        let (sections, fields) = in_sections(visit, ty, fields);
        let has_rows = fields.iter().any(|field| field.is_wide);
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
        // What it's called when nobody has given it a title. The front page is the site, and a template is nothing that visitors see.
        let instead = match visitors.is_chosen(&entry.post) {
            true => Some(site::title().await?).filter(|site| !site.is_empty()),
            false => called("", &entry.page).filter(|_| entry.post.post_type != template::TYPE),
        };
        let for_page = data! {
            id => entry.id.to_string(), version => entry.version.to_string(), title => entry.title, slug => entry.slug,
            state, base, site => whole.split_once("://").map_or(whole.as_str(), |(_, host)| host),
            list => list_of(&ty.name), list_name => name_of(visit, ty)?, page => page_of(entry.id), ty => ty.name,
            language => entry.post.language.as_str(),
            language_name => language.map(|(language, _)| language.name),
            only_one_language => language::list(&desk.storage).await?.len() < 2,
            author => entry.post.author_id.map(|id| author.get(id)),
            published => entry.post.published_at.filter(|_| state != "draft").map(|at| When::new(visit, at)),
            hierarchical => ty.hierarchical, only_inside => ty.only_inside, parent => entry.parent.map(|id| id.to_string()), parents,
            fields, sections, for_search, has_rows, later, live, front, start => description_of(&entry.page),
            heading => instead,
            site_title => site::title().await?,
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
pub(in super::super) struct Shown {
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
    /// Whether it's what we ask about search engines, on every site.
    is_for_search: bool,
    /// `{ "field": …, "is": [ … ] }`, as text for the script.
    show_when: Option<String>,
    /// Whether it holds others: fields, rows, or what it points at. The rest is only for those.
    holds: bool,
    /// Whether it needs the width of the page.
    is_wide: bool,
    /// The names on the way to it, such as `days.talks`. A row can move between the lists that have the same.
    shape: String,
    /// The kinds of row, each with its fields. A group has one.
    rows: Vec<RowKind>,
    /// What it can point at: `posts`, `terms` or `users`, and which of them.
    to: Option<&'static str>,
    only: Vec<String>,
    several: bool,
    /// What the button says that adds a row, when it has its own words.
    add_label: String,
}

#[derive(Debug, Serialize)]
struct RowKind {
    /// Its name, which is empty when there is only one kind.
    name: String,
    label: String,
    fields: Vec<Shown>,
}

/// Fields under a name of their own. Where a plugin brings the type, it says which belong together.
#[derive(Debug, Serialize)]
struct Section {
    key: String,
    name: String,
    fields: Vec<Shown>,
}

/// The sections, and the fields that are in none.
#[cfg(unix)]
fn in_sections(visit: &Visit, ty: &PostType, mut fields: Vec<Shown>) -> (Vec<Section>, Vec<Shown>) {
    let set = plugins::of(&visit.request);
    let brought = set.content_type(&ty.name);
    let mut sections = Vec::new();
    for section in brought.iter().flat_map(|ty| &ty.about.sections) {
        // In the order of the section.
        let mut own = Vec::new();
        for name in &section.fields {
            if let Some(at) = fields.iter().position(|field| field.name == *name) {
                own.push(fields.remove(at));
            }
        }
        if !own.is_empty() {
            sections.push(Section {
                key: section.key.clone(),
                name: section.name.in_language(visit.language.tag()).to_owned(),
                fields: own,
            });
        }
    }
    (sections, fields)
}

#[cfg(not(unix))]
fn in_sections(_: &Visit, _: &PostType, fields: Vec<Shown>) -> (Vec<Section>, Vec<Shown>) {
    (Vec::new(), fields)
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
        // What may not leave the site can't be filled in either, and neither can what holds it.
        let is_sent = fields::sent(schema, &field.name, Json::Null).is_some();
        let is_of_template = |name: &str| ty.name == template::TYPE && field.name == name;
        match control(visit, field, "")?.filter(|_| is_sent) {
            Some(shown) if is_of_template(template::WHERE) => can.push(Shown {
                label: label_of(visit, ty, field)?,
                kind: "where",
                holds: false,
                is_wide: false,
                rows: Vec::new(),
                ..shown
            }),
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

/// What someone fills in for a field, in something with the shape `above`. `None` when there is nothing for it here yet.
pub(in super::super) fn control(visit: &Visit, field: &Field, above: &str) -> laravel::Result<Option<Shown>> {
    let mut shown = Shown {
        name: field.name.clone(),
        label: field.label.clone(),
        help: field.help.clone(),
        required: field.required,
        show_when: field
            .show_when
            .as_ref()
            .map(|when| json!({ "field": when.field, "is": when.is }).to_string()),
        shape: format!("{above}{}", field.name),
        add_label: field.add_label.clone(),
        ..Shown::text("", String::new())
    };
    let most = |max: Option<u64>| max.map(|max| u32::try_from(max).map_or(f64::MAX, f64::from));
    shown.holds = matches!(
        field.ty,
        FieldType::Group(_)
            | FieldType::Repeater { .. }
            | FieldType::FlexibleContent { .. }
            | FieldType::Gallery
            | FieldType::File
            | FieldType::Relation { .. }
    );
    shown.is_wide = shown.holds || field.ty == FieldType::RichText;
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
        FieldType::Group(fields) => {
            shown.kind = "group";
            shown.rows = vec![row_kind(visit, "", "", fields, &shown.shape)?];
        }
        FieldType::Repeater { fields, max, .. } => {
            (shown.kind, shown.max) = ("rows", most(*max));
            shown.rows = vec![row_kind(visit, "", "", fields, &shown.shape)?];
        }
        FieldType::FlexibleContent { layouts, max, .. } => {
            (shown.kind, shown.max) = ("rows", most(*max));
            for Layout { name, label, fields } in layouts {
                let above = format!("{}.{name}", shown.shape);
                shown.rows.push(row_kind(visit, name, label, fields, &above)?);
            }
        }
        FieldType::Gallery => {
            shown.kind = "gallery";
            let mut description = Shown::text("description", visit.text("description")?);
            (description.kind, description.longest) = ("lines", Some(2000));
            description.help = visit.text("description-help")?;
            let mut decorative = Shown::text("decorative", visit.text("only-decoration")?);
            decorative.kind = "yes";
            shown.rows = vec![RowKind {
                name: String::new(),
                label: String::new(),
                fields: vec![description, decorative],
            }];
        }
        FieldType::File => (shown.kind, shown.max) = ("file", Some(1.0)),
        FieldType::Relation {
            to,
            only,
            multiple,
            max,
        } => {
            shown.kind = "chosen";
            shown.to = Some(match to {
                Target::Posts => "posts",
                Target::Terms => "terms",
                Target::Users => "users",
            });
            shown.only.clone_from(only);
            shown.several = *multiple;
            shown.max = most(*max).filter(|_| *multiple);
        }
        FieldType::RichText => shown.kind = "rich",
        FieldType::Page | FieldType::Newer(_) => return Ok(None),
    }
    Ok(Some(shown))
}

fn row_kind(visit: &Visit, name: &str, label: &str, fields: &[Field], shape: &str) -> laravel::Result<RowKind> {
    let mut shown = Vec::new();
    for field in fields {
        shown.extend(control(visit, field, &format!("{shape}."))?);
    }
    Ok(RowKind {
        name: name.to_owned(),
        label: label.to_owned(),
        fields: shown,
    })
}

impl Shown {
    /// The same under another label.
    pub fn called(self, label: &str) -> Self {
        Self {
            label: label.to_owned(),
            ..self
        }
    }

    /// A line of text, which every other kind begins from.
    fn text(name: &str, label: String) -> Self {
        Self {
            name: name.to_owned(),
            label,
            help: String::new(),
            required: false,
            kind: "text",
            min: None,
            max: None,
            longest: None,
            step: "any",
            choices: Vec::new(),
            is_for_search: false,
            show_when: None,
            holds: false,
            is_wide: false,
            shape: String::new(),
            rows: Vec::new(),
            to: None,
            only: Vec::new(),
            several: false,
            add_label: String::new(),
        }
    }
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
