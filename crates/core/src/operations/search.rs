//! What the site says to search engines: what people and programs can do with it (record 0016).

use serde_json::{Value as Json, json};

use super::Host;
use crate::access::{Access, Action, Caller};
use crate::content::{SearchSettings, language, search};
use crate::ports::Storage;
use crate::{ChangeSet, Error, LanguageTag, Result};

/// The operations on what the site says to search engines.
#[derive(Debug)]
pub struct SearchEngines<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// It as someone sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchView {
    /// Its version, which a change says that it started from. 0 before anyone has changed it.
    pub version: u64,
    /// What the site says.
    pub settings: SearchSettings,
    /// What the caller may do with it.
    pub allowed: Vec<Action>,
}

impl SearchView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = self.settings.to_json();
        json["version"] = json!(self.version);
        json["allowed"] = self.allowed.iter().map(|action| action.as_str()).collect();
        json
    }
}

impl<'a, S: Storage, H: Host> SearchEngines<'a, S, H> {
    /// The operations in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    /// What the site says now.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write on the site.
    pub async fn get(&self, caller: &Caller) -> Result<SearchView> {
        let access = Access::load(self.storage, caller).await?;
        access.check_search(Action::UseSearchEngines)?;
        let (settings, row) = search::load(self.storage).await?;
        Ok(SearchView {
            version: row.map_or(0, |row| row.version),
            settings,
            allowed: access.allowed_with_search(),
        })
    }

    /// Change what is in `changes`, as [`SearchSettings::changed`] says. Every page has it from the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::Invalid`] when something isn't right, and
    /// [`Error::ReadAgain`] when someone has changed it since `seen`.
    pub async fn change(&self, caller: &Caller, seen: u64, changes: &Json) -> Result<SearchView> {
        let access = Access::load(self.storage, caller).await?;
        access.check_search(Action::ChangeSearchEngines)?;
        let (before, row) = search::load(self.storage).await?;
        let overtaken = || Error::ReadAgain("someone else has changed this since. Read it again".into());
        if row.as_ref().map_or(0, |row| row.version) != seen {
            return Err(overtaken());
        }
        let languages = language::list(self.storage).await?;
        let languages: Vec<LanguageTag> = languages.into_iter().map(|language| language.tag).collect();
        let after = before.changed(changes, &languages)?;
        if after == before {
            return self.get(caller).await;
        }
        let clocks = row.iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        let mut builder = ChangeSet::builder(self.host, self.host, hlc, access.actor(), self.host.origin())?;
        search::save(&mut builder, row.as_ref(), &after)?;
        match self.storage.apply(&builder.build()).await {
            // Two at once: the other one was first.
            Err(Error::Conflict { .. } | Error::Duplicate { .. }) => return Err(overtaken()),
            done => drop(done?),
        }
        self.get(caller).await
    }
}
