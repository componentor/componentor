//! How a content type is shown on the site (record 0015, decision 15): the design around each of its entries, and a page that
//! lists them. Both are made with its fields in them, and are changed in the builder like any other.

use componentor_core::access::{Action, design};
use componentor_core::content::fields;
use componentor_core::content::template::{self, On, Part, Rule, WHERE};
use componentor_core::content::{PostStatus, PostType};
use componentor_core::operations::types::TypeDetails;
use componentor_core::operations::{Find, FoundEntry, NewEntry, slug_from};
use componentor_core::page::{design_for, design_of_all};
use componentor_core::schema::{Fields, Location};
use componentor_core::{Error, Id};
use serde::Serialize;
use serde_json::{Map, Value as Json};

use super::super::content::{Desk, caller, page_of, state};
use crate::changes::SystemRandom;
use crate::people::Person;

/// A template that is around the entries of a type.
#[derive(Debug, Serialize)]
pub struct Design {
    title: String,
    /// Where it's changed.
    page: String,
    state: &'static str,
}

/// What there is for visitors.
#[derive(Debug, Serialize)]
pub struct OnSite {
    designs: Vec<Design>,
    /// Whether this person makes designs.
    may_design: bool,
    may_list: bool,
    /// The page that lists them, if there's one.
    list: Option<String>,
}

impl OnSite {
    /// `None` for a type that nobody can write in yet, and for posts and pages, which every site shows already.
    pub async fn of(desk: &Desk, person: &Person, details: &TypeDetails) -> componentor_core::Result<Option<Self>> {
        if details.is_new || details.is_built_in {
            return Ok(None);
        }
        let may_design = person.access.has(design::CHANGE);
        let mut designs = Vec::new();
        if may_design {
            for entry in templates(desk, person, None).await? {
                if is_for(&entry.post.fields, &details.name) {
                    designs.push(Design {
                        title: entry.title.clone(),
                        page: page_of(entry.id),
                        state: state(entry.post.status, entry.unpublished_changes),
                    });
                }
            }
        }
        let may_list = person.access.has("edit_pages");
        let list = match may_list {
            true => page_that_lists(desk, person, &details.name).await?.map(page_of),
            false => None,
        };
        Ok(Some(Self {
            designs,
            may_design,
            may_list,
            list,
        }))
    }
}

async fn templates(
    desk: &Desk,
    person: &Person,
    status: Option<PostStatus>,
) -> componentor_core::Result<Vec<FoundEntry>> {
    let find = Find {
        post_type: template::TYPE.to_owned(),
        status,
        limit: Some(100),
        ..Find::default()
    };
    Ok(desk.content().list(&caller(person), &find).await?.entries)
}

/// Whether it's around the entries of just this type.
fn is_for(fields: &Map<String, Json>, ty: &str) -> bool {
    let is_this = |rule: &Rule| rule.is_there && matches!(&rule.on, On::Type(on) if on == ty);
    Part::of(fields) == Some(Part::Single) && Rule::all(fields).iter().any(is_this)
}

/// The fields that a type has now.
pub async fn fields_of(desk: &Desk, ty: &str) -> componentor_core::Result<Fields> {
    let at = [Location::PostType(ty.to_owned())];
    Ok(fields::of_each(desk.storage(), &at).await?.pop().unwrap_or_default())
}

/// A new template around the entries of `ty`, with each of its fields in it.
pub async fn new_design(desk: &Desk, ty: &PostType, title: String) -> componentor_core::Result<NewEntry> {
    let fields = fields_of(desk, &ty.name).await?;
    let page = design_for(&ty.name, &fields.offers(), desk.elements(), &SystemRandom)?;
    let rule = Rule {
        is_there: true,
        on: On::Type(ty.name.clone()),
    };
    let fields = [
        (template::PART.to_owned(), Part::Single.as_str().into()),
        (WHERE.to_owned(), [rule].iter().map(Rule::to_json).collect()),
    ];
    Ok(NewEntry {
        post_type: template::TYPE.to_owned(),
        title,
        fields: fields.into_iter().collect(),
        content: Some(page.to_json()),
        ..NewEntry::default()
    })
}

/// Make that template, or give the one there is.
pub async fn design(desk: &Desk, person: &Person, ty: &PostType) -> componentor_core::Result<Id> {
    let mut there = templates(desk, person, None).await?.into_iter();
    if let Some(entry) = there.find(|entry| is_for(&entry.post.fields, &ty.name)) {
        return Ok(entry.id);
    }
    let new = new_design(desk, ty, ty.label.clone()).await?;
    Ok(desk.content().create(&caller(person), &new).await?.id)
}

/// The page with a list of the entries of `ty`: one that visitors have before one that somebody works on, and the one that was
/// changed last of several. Only one that this person may change, because that's what they are led to it for.
async fn page_that_lists(desk: &Desk, person: &Person, ty: &str) -> componentor_core::Result<Option<Id>> {
    let find = Find {
        post_type: "page".to_owned(),
        lists: Some(ty.to_owned()),
        limit: Some(100),
        ..Find::default()
    };
    let mut there = desk.content().list(&caller(person), &find).await?.entries;
    there.retain(|entry| entry.allowed.contains(&Action::Edit));
    let live = there.iter().find(|entry| entry.post.status == PostStatus::Publish);
    Ok(live.or(there.first()).map(|entry| entry.id))
}

/// Make a page that lists the entries of `ty`, as a draft, or give the one there is.
/// Its address is made from `address`, because the name of the type is where each of the entries is, and no page can be there.
pub async fn list(desk: &Desk, person: &Person, ty: &PostType, address: &str) -> componentor_core::Result<Id> {
    if let Some(there) = page_that_lists(desk, person, &ty.name).await? {
        return Ok(there);
    }
    let fields = fields_of(desk, &ty.name).await?;
    let page = design_of_all(&ty.name, &ty.label, &fields, desk.elements(), &SystemRandom)?;
    let new = NewEntry {
        post_type: "page".to_owned(),
        title: ty.label.clone(),
        slug: slug_from(address),
        content: Some(page.to_json()),
        ..NewEntry::default()
    };
    Ok(desk.content().create(&caller(person), &new).await?.id)
}

/// The type, when it's published and the site's own.
pub async fn live(desk: &Desk, name: &str) -> componentor_core::Result<PostType> {
    let ty = componentor_core::content::post_type::find(desk.storage(), name).await?;
    if ty.hidden || ["post", "page"].contains(&ty.name.as_str()) {
        return Err(Error::NotFound);
    }
    Ok(ty)
}
