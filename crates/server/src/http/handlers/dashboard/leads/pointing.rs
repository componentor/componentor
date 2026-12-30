//! What a field can point at: entries, terms and people, found by what they're called, and what the ones are called that it
//! points at already. Which of them this person may know is for the core to say; here they get words and addresses.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::content::{Post, PostStatus, PostType, post_type, taxonomy};
use componentor_core::operations::{Pointed, Wanted};
use componentor_core::schema::Target;
use componentor_core::visitors::Visitors;
use componentor_core::{Id, LanguageTag};
use laravel::prelude::*;
use serde_json::json;

use super::super::content::{Desk, caller, name_of, state};
use super::super::visit::Visit;
use super::{Asked, Lead, MOST, encoded, kind_of};
use crate::api::MOST_POINTED;
use crate::limits::Counted;
use crate::people::Person;

pub(super) struct Pointing<'a> {
    pub visit: &'a Visit,
    pub person: &'a Person,
    pub desk: &'a Desk,
    pub visitors: &'a Visitors<'a, Counted>,
    pub language: &'a LanguageTag,
}

impl Pointing<'_> {
    pub async fn answer(&self, to: &str, asked: &Asked) -> laravel::Result<Response> {
        let Some(to) = Target::called(to) else {
            return Ok(StatusCode::UNPROCESSABLE_ENTITY.into_response());
        };
        if let Some(ids) = &asked.ids {
            // The script asks for no more.
            let ids = parts(Some(ids)).filter_map(|id| id.parse().ok()).take(MOST_POINTED);
            let found = self.called(to, ids.collect()).await?;
            return Ok(Json(json!({ "found": found, "says": "" })).into_response());
        }
        let wanted = Wanted {
            to,
            only: parts(asked.only.as_deref()).map(str::to_owned).collect(),
            language: Some(self.language.clone()),
            search: asked.find.clone(),
            limit: Some(MOST),
        };
        let (found, more) = self.desk.content().pointable(&caller(self.person), &wanted).await?;
        let found = self.leads(found).await?;
        let says = match (more, found.is_empty()) {
            (true, _) => self.visit.text("menu-add-more")?,
            (false, true) => self.visit.text("menu-add-found-nothing")?,
            (false, false) => String::new(),
        };
        Ok(Json(json!({ "found": found, "says": says })).into_response())
    }

    /// What is known about these. The ones that are gone aren't there.
    pub async fn called(&self, to: Target, ids: BTreeSet<Id>) -> laravel::Result<Vec<Lead>> {
        let found = self.desk.content().pointed_at(&caller(self.person), to, ids).await?;
        self.leads(found).await
    }

    async fn leads(&self, found: Vec<Pointed>) -> laravel::Result<Vec<Lead>> {
        let storage = self.desk.storage();
        let is_any = |is: fn(&Pointed) -> bool| found.iter().any(is);
        let types = match is_any(|one| matches!(one, Pointed::Entry { .. })) {
            true => post_type::list(storage).await?,
            false => Vec::new(),
        };
        let taxonomies = match is_any(|one| matches!(one, Pointed::Term(_))) {
            true => self.taxonomies().await?,
            false => BTreeMap::new(),
        };
        let mut leads = Vec::new();
        for one in found {
            let id = one.id();
            leads.push(match one {
                Pointed::Entry { post, title, slug } => {
                    let Some(ty) = types.iter().find(|ty| ty.name == post.post_type) else {
                        continue;
                    };
                    self.post(*post, &title, &slug, ty).await?
                }
                Pointed::Term(term) => Lead {
                    kind: taxonomies.get(&term.taxonomy).cloned().unwrap_or(term.taxonomy),
                    ..named(id, term.name)
                },
                Pointed::Person(_, name) => named(id, name),
                Pointed::Hidden(_) => named(id, self.visit.text("row-pointed-hidden")?),
            });
        }
        Ok(leads)
    }

    async fn post(&self, post: Post, title: &str, slug: &str, ty: &PostType) -> laravel::Result<Lead> {
        let id = post.id;
        let is_live = post.status == PostStatus::Publish;
        let post = Post {
            slug: if is_live { post.slug.clone() } else { slug.to_owned() },
            ..post
        };
        let address = match post.slug.as_str() {
            "" => None,
            _ => self.visitors.address(&post).await?,
        };
        let state = state(post.status, false);
        Ok(Lead {
            name: match title {
                "" => self.visit.text("no-title")?,
                title => title.to_owned(),
            },
            kind: kind_of(self.visit, &ty.name)?.map_or_else(|| name_of(self.visit, ty), Ok)?,
            address: address.map(|address| encoded(&address)).unwrap_or_default(),
            id: Some(id.to_string()),
            state: match is_live {
                true => None,
                false => Some((state, self.visit.text(&format!("status-{state}"))?)),
            },
        })
    }

    /// What each taxonomy is called.
    async fn taxonomies(&self) -> laravel::Result<BTreeMap<String, String>> {
        let mut labels = BTreeMap::new();
        for one in taxonomy::list(self.desk.storage()).await? {
            let label = ["singular", "plural"].iter().find_map(|name| one.labels[name].as_str());
            labels.insert(one.name.clone(), label.unwrap_or(&one.name).to_owned());
        }
        Ok(labels)
    }
}

fn parts(text: Option<&str>) -> impl Iterator<Item = &str> {
    text.unwrap_or_default().split(',').filter(|part| !part.is_empty())
}

/// Something that only has a name.
fn named(id: Id, name: String) -> Lead {
    Lead {
        name,
        kind: String::new(),
        address: String::new(),
        id: Some(id.to_string()),
        state: None,
    }
}
