//! What a field of an entry can point at: entries, terms and people, found by what they're called, and what the ones are called
//! that it points at already (record 0015, decision 46).
//!
//! Entries are those that the caller may read. Terms and the names of those who write are known to everybody who writes here. The
//! others who have an account are only found by who may see the list of them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::find::page_size;
use super::{Content, Find, Host};
use crate::access::{Access, Action, Caller, Subject, roles, users};
use crate::content::{Post, PostStatus, Term, all_with_ids, post, post_type};
use crate::ports::Storage;
use crate::query::{Filter, Target as On};
use crate::record::{Kind, Record, Scalar};
use crate::schema::Target;
use crate::{Error, Id, LanguageTag, Query, Result};

/// What somebody looks for, to point at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// What the field points at.
    pub to: Target,
    /// The types or taxonomies that it takes. All of them when it's empty.
    pub only: Vec<String>,
    /// Only in this language. People have none.
    pub language: Option<LanguageTag>,
    /// A part of what it's called.
    pub search: Option<String>,
    /// How many, and of entries how many of each type. 1 to 100, and 20 if nobody says.
    pub limit: Option<u32>,
}

/// Something that a field can point at.
#[derive(Debug, Clone, PartialEq)]
pub enum Pointed {
    /// An entry, with its title and slug, which are those of the working copy.
    Entry {
        /// The entry.
        post: Box<Post>,
        /// Its title. Empty when nobody has written one.
        title: String,
        /// The part of its address that is its own.
        slug: String,
    },
    /// A term.
    Term(Box<Term>),
    /// Somebody, with their name.
    Person(Id, String),
    /// Something that is there, but the caller may not know what it's called.
    Hidden(Id),
}

impl Pointed {
    /// The id that the field keeps.
    #[must_use]
    pub fn id(&self) -> Id {
        match self {
            Self::Entry { post, .. } => post.id,
            Self::Term(term) => term.id,
            Self::Person(id, _) | Self::Hidden(id) => *id,
        }
    }

    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = match self {
            Self::Entry { post, title, .. } => json!({
                "name": title,
                "type": post.post_type,
                "status": post.status.as_str(),
                "language": post.language.as_str(),
            }),
            Self::Term(term) => json!({
                "name": term.name,
                "taxonomy": term.taxonomy,
                "language": term.language.as_str(),
            }),
            Self::Person(_, name) => json!({ "name": name }),
            Self::Hidden(_) => json!({ "hidden": true }),
        };
        json["id"] = self.id().to_string().into();
        json
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// What a field can point at, by what it's called, and whether there is more of it. Published entries come first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write here, and [`Error::Invalid`] when the limit is wrong.
    pub async fn pointable(&self, caller: &Caller, wanted: &Wanted) -> Result<(Vec<Pointed>, bool)> {
        let access = self.who_writes(caller).await?;
        let limit = page_size(wanted.limit)?;
        let search = wanted.search.as_deref().unwrap_or_default().trim().to_lowercase();
        match wanted.to {
            Target::Posts => self.entries_to_point_at(caller, wanted, &search).await,
            Target::Terms => self.terms_to_point_at(wanted, &search, limit).await,
            Target::Users => {
                let mut people = self.known_people(&access).await?;
                people.retain(|(_, name)| name.to_lowercase().contains(&search));
                let more = people.len() > limit;
                people.truncate(limit);
                Ok((
                    people.into_iter().map(|(id, name)| Pointed::Person(id, name)).collect(),
                    more,
                ))
            }
        }
    }

    /// What the entries, terms or people with these ids are called. The ones that are gone aren't there, and the ones that the
    /// caller may not know of are [hidden](Pointed::Hidden): what points at them says so, and they aren't gone.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write here.
    pub async fn pointed_at(&self, caller: &Caller, to: Target, ids: BTreeSet<Id>) -> Result<Vec<Pointed>> {
        let access = self.who_writes(caller).await?;
        let mut found = Vec::new();
        match to {
            Target::Posts => {
                for id in ids {
                    match self.get(caller, id).await {
                        Ok(entry) => found.push(Pointed::Entry {
                            post: Box::new(entry.post),
                            title: entry.title,
                            slug: entry.slug,
                        }),
                        Err(Error::Refused(_) | Error::NotFound) => {
                            if post::load(self.storage, id).await?.is_some() {
                                found.push(Pointed::Hidden(id));
                            }
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
            Target::Terms => {
                for record in all_with_ids(self.storage, Kind::Term, ids).await? {
                    found.push(Pointed::Term(Box::new(Term::from_record(&record)?)));
                }
            }
            Target::Users => {
                let known: BTreeMap<_, _> = self.known_people(&access).await?.into_iter().collect();
                for user in all_with_ids(self.storage, Kind::User, ids).await? {
                    found.push(match known.get(&user.id) {
                        Some(name) => Pointed::Person(user.id, name.clone()),
                        None => Pointed::Hidden(user.id),
                    });
                }
            }
        }
        Ok(found)
    }

    /// What the caller may do, if they write any kind of entry.
    async fn who_writes(&self, caller: &Caller) -> Result<Access> {
        let access = self.access(caller).await?;
        // Whether an AI tool may read at all.
        access.check(Action::Find, &Subject::of_type(""))?;
        let types = post_type::list(self.storage).await?;
        if types.iter().any(|ty| access.has(&roles::capability("edit", &ty.name))) {
            return Ok(access);
        }
        let reason = "only those who write here can look for what a field points at".into();
        Err(access.refuse(Action::Find, &Subject::of_type(""), reason))
    }

    async fn entries_to_point_at(
        &self,
        caller: &Caller,
        wanted: &Wanted,
        search: &str,
    ) -> Result<(Vec<Pointed>, bool)> {
        let (mut found, mut more) = (Vec::new(), false);
        for ty in post_type::list(self.storage).await? {
            let is_wanted = if wanted.only.is_empty() {
                !ty.hidden
            } else {
                wanted.only.contains(&ty.name)
            };
            if !is_wanted {
                continue;
            }
            let find = Find {
                post_type: ty.name,
                language: wanted.language.clone(),
                search: Some(search.to_owned()).filter(|search| !search.is_empty()),
                limit: wanted.limit,
                ..Find::default()
            };
            let list = self.list(caller, &find).await?;
            more |= list.next.is_some();
            let mut entries = list.entries;
            entries.sort_by_key(|entry| (entry.post.status != PostStatus::Publish, entry.title.to_lowercase()));
            found.extend(entries.into_iter().map(|entry| Pointed::Entry {
                post: Box::new(entry.post),
                title: entry.title,
                slug: entry.slug,
            }));
        }
        Ok((found, more))
    }

    /// The first terms with `search` in their names, by name. The database may give some that don't have it.
    async fn terms_to_point_at(&self, wanted: &Wanted, search: &str, limit: usize) -> Result<(Vec<Pointed>, bool)> {
        let mut query = Query::new(Kind::Term).order_by("name", false).limit(100);
        if let Some(language) = &wanted.language {
            query = query.column_eq("language", Scalar::Text(language.to_string()));
        }
        if !wanted.only.is_empty() {
            query = query.filter(Filter::In {
                target: On::Column("taxonomy".into()),
                values: wanted.only.iter().cloned().map(Scalar::Text).collect(),
            });
        }
        if !search.is_empty() {
            query = query.filter(Filter::MayContain {
                column: "name".into(),
                text: search.to_owned(),
            });
        }
        let mut found = Vec::new();
        loop {
            let page = self.storage.query(&query).await?;
            for record in &page.records {
                let term = Term::from_record(record)?;
                if !term.name.to_lowercase().contains(search) {
                    continue;
                }
                if found.len() == limit {
                    return Ok((found, true));
                }
                found.push(Pointed::Term(Box::new(term)));
            }
            match page.next {
                Some(next) => query = query.after(next),
                None => return Ok((found, false)),
            }
        }
    }

    /// The people whose names the caller may know, by name.
    async fn known_people(&self, access: &Access) -> Result<Vec<(Id, String)>> {
        let sees_all = access.has(roles::LIST_USERS);
        let write: BTreeSet<String> = roles::list(self.storage)
            .await?
            .into_iter()
            .filter(|role| role.capabilities.iter().any(|name| name.starts_with("edit_")))
            .map(|role| role.name)
            .collect();
        let all: Vec<(Record, BTreeSet<String>)> = users::list(self.storage).await?;
        let known = all
            .into_iter()
            .filter(|(_, roles)| sees_all || !roles.is_disjoint(&write));
        Ok(known.map(|(user, _)| (user.id, users::name_of(&user))).collect())
    }
}
