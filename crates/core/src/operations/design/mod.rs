//! The design of the site: what people and programs can do with it (record 0005, decision 20).

use serde_json::{Value as Json, json};

mod fonts;

pub use fonts::{FontRemoved, NewFont};

use super::Host;
use super::body::actor_to_json;
use crate::access::{Access, Action, Caller};
use crate::content::design;
use crate::design::{CSS, Design, no_such_token};
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::Kind;
use crate::{Actor, Error, Result};

/// The operations on the design.
#[derive(Debug)]
pub struct Designs<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// The design as someone sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignView {
    /// Its version, which a change says that it started from. 0 before anyone has changed it.
    pub version: u64,
    /// The design.
    pub design: Design,
    /// What the caller may do with it.
    pub allowed: Vec<Action>,
}

impl DesignView {
    /// It as JSON: every token it has, and only what the site has changed.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "version": self.version,
            "tokens": self.design.tokens(),
            "styles": self.design.styles().to_json(),
            "fonts": self.design.fonts().view(),
            "css": self.design.css(),
            "changed": self.design.to_json(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        })
    }
}

/// A change of the design, for whoever has a page open where it's seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignNews {
    /// Its position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// The version of the design after it.
    pub version: u64,
    /// Who did it.
    pub by: Actor,
}

impl DesignNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "design": self.version, "by": actor_to_json(&self.by) })
    }
}

impl<'a, S: Storage, H: Host> Designs<'a, S, H> {
    /// The operations on the design in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    /// The design.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write on the site.
    pub async fn get(&self, caller: &Caller) -> Result<DesignView> {
        let access = Access::load(self.storage, caller).await?;
        access.check_design(Action::UseDesign)?;
        let (design, row) = design::load(self.storage).await?;
        Ok(DesignView {
            version: row.map_or(0, |row| row.version),
            design,
            allowed: access.allowed_with_design(),
        })
    }

    /// What of `changes`, which follow each other in the log, `caller` may know: every change of the design, if they may
    /// use it now, and otherwise nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<DesignNews>> {
        let is_design = |change: &&StoredChange| {
            change.event.kind == Kind::Option && change.event.action.as_deref() == Some(design::CHANGE)
        };
        let mut changes = changes.iter().filter(is_design).peekable();
        if changes.peek().is_none() {
            return Ok(Vec::new());
        }
        let access = Access::load(self.storage, caller).await?;
        if access.check_design(Action::UseDesign).is_err() {
            return Ok(Vec::new());
        }
        let (_, row) = design::load(self.storage).await?;
        let version = row.map_or(0, |row| row.version);
        let news = changes.map(|change| DesignNews {
            seq: change.seq,
            version,
            by: change.event.actor.clone(),
        });
        Ok(news.collect())
    }

    /// Change some tokens and named styles, and the CSS of the site. The others stay, and one that is `null` is as it was from the
    /// start. Every page has the new design from the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::Invalid`] when something isn't right, and
    /// [`Error::ReadAgain`] when someone has changed the design since `seen`.
    pub async fn change(&self, caller: &Caller, seen: u64, changes: &Json) -> Result<DesignView> {
        let access = Access::load(self.storage, caller).await?;
        let parts = changes.as_object();
        if parts.is_some_and(|parts| parts.contains_key(CSS)) {
            access.check_design(Action::ChangeSiteCss)?;
        }
        if parts.is_none_or(|parts| parts.is_empty() || parts.keys().any(|part| part != CSS)) {
            access.check_design(Action::ChangeDesign)?;
        }
        let (before, row) = design::load(self.storage).await?;
        let version = row.as_ref().map_or(0, |row| row.version);
        let overtaken = || Error::ReadAgain("someone else has changed the design since. Read it again".into());
        if version != seen {
            return Err(overtaken());
        }
        let after = before.changed(changes)?;
        let mut new = after.styles().new_tokens(before.styles()).into_iter();
        if let Some(token) = new.find(|token| !after.has(token)) {
            return Err(Error::Invalid(no_such_token(token)));
        }
        if after == before {
            return self.get(caller).await;
        }
        match self.write(&access, row.as_ref(), &before, &after).await {
            // Two at once: the other one was first.
            Err(Error::Conflict { .. }) => return Err(overtaken()),
            done => done?,
        }
        self.get(caller).await
    }
}
