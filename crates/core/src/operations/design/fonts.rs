//! The fonts of the site's own: bringing them, where they are used, and deleting them (record 0005, decision 42).
//!
//! Which there are is a part of the design. Whoever brings a font has read the file and kept it first, as with pictures: its key is
//! [set aside](crate::ports::Storage::set_aside), the file is written, and the change of the design takes the key. A font that
//! is deleted leaves its key, and the clean-up deletes the file.

use std::collections::BTreeSet;

use super::{DesignView, Designs};
use crate::access::{Access, Action, Caller};
use crate::changeset::conflict;
use crate::content::design;
use crate::content::fields::CONTENT;
use crate::design::{Design, FontFile};
use crate::files::FileKey;
use crate::operations::{Host, Uses, until_written};
use crate::page::any_look;
use crate::ports::Storage;
use crate::query::Query;
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSet, Error, Id, Result};

/// The most that all files of fonts take together.
const MOST_BYTES: u64 = 100 * 1024 * 1024;

/// How many entries are looked through at once.
const AT_ONCE: u32 = 100;

/// A file that somebody brings, which has been read and kept.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFont {
    /// What its family is called.
    pub name: String,
    /// What it's like: `sans`, `serif` or `mono`. That is seen for as long as the font isn't there.
    pub like: String,
    /// The file.
    pub file: FontFile,
}

/// What came of deleting a font.
#[derive(Debug, Clone, PartialEq)]
pub enum FontRemoved {
    /// It's gone, and this is the design without it.
    Gone(Box<DesignView>),
    /// Nothing was deleted, because it's used here.
    IsUsed(Uses),
}

impl<S: Storage, H: Host> Designs<'_, S, H> {
    /// Whether the caller may bring fonts. Asked before a file is read, and again when it's added.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub async fn may_add_fonts(&self, caller: &Caller) -> Result<()> {
        Access::load(self.storage, caller).await?.check_design(Action::AddFont)
    }

    /// Bring files of fonts. Each goes into the family with its name, which is made when there's none, and takes the place of a
    /// file there for the same words. Gives the design, and the short names of the families in the order of the files.
    ///
    /// Nobody has to say which version of the design they have seen: nothing that somebody has chosen changes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when a name can't be one or there are too
    /// many.
    pub async fn add_fonts(&self, caller: &Caller, fonts: &[NewFont]) -> Result<(DesignView, Vec<String>)> {
        if fonts.is_empty() {
            return Err(Error::Invalid("there are no fonts to add".into()));
        }
        let names = until_written!(async {
            let access = Access::load(self.storage, caller).await?;
            access.check_design(Action::AddFont)?;
            let (before, row) = design::load(self.storage).await?;
            let mut after = before.clone();
            let mut names = Vec::new();
            for new in fonts {
                let (with_it, short) = after.with_font(&new.name, &new.like, new.file.clone())?;
                after = with_it;
                names.push(short);
            }
            let files = after.fonts().iter().flat_map(|(_, family)| &family.files);
            if files.map(|file| file.bytes).sum::<u64>() > MOST_BYTES {
                let most = MOST_BYTES / 1024 / 1024;
                return Err(Error::Invalid(format!(
                    "all fonts of a site can take {most} MB together. Delete one that isn't used"
                )));
            }
            self.write(&access, row.as_ref(), &before, &after).await?;
            Ok(names)
        })?;
        Ok((self.get(caller).await?, names))
    }

    /// Where a font is used, by its short name: the tokens that say it, the CSS of the site, and the entries with CSS that names
    /// it. Empty when nothing does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller doesn't write on the site, and [`Error::NotFound`] when there's no such font.
    pub async fn font_uses(&self, caller: &Caller, short: &str) -> Result<Uses> {
        let access = Access::load(self.storage, caller).await?;
        access.check_design(Action::UseDesign)?;
        let (design, _) = design::load(self.storage).await?;
        self.uses_of(&access, &design, short).await
    }

    async fn uses_of(&self, access: &Access, design: &Design, short: &str) -> Result<Uses> {
        let family = design.fonts().get(short).ok_or(Error::NotFound)?;
        let token = format!("font.{short}");
        let is_it = |text: &str| text == token || family.is_named_in(short, text);
        let entries = self.entries_with(&is_it).await?;
        let mut uses = Uses::of_entries(self.storage, self.host, access, &entries).await?;
        uses.design = design.parts_with_font(short);
        Ok(uses)
    }

    /// The entries with `is_it` in the look of an element, live or as they are being worked on. No index has this, so all of them
    /// are looked through. That is only done when somebody asks about one font.
    async fn entries_with(&self, is_it: &impl Fn(&str) -> bool) -> Result<BTreeSet<Id>> {
        let mut found = BTreeSet::new();
        for kind in [Kind::Post, Kind::Draft] {
            let mut query = Query::new(kind).limit(AT_ONCE);
            loop {
                let page = self.storage.query(&query).await?;
                let with_it = page.records.iter().filter(|record| has_look(record, is_it));
                found.extend(with_it.map(|record| record.id));
                let Some(next) = page.next else { break };
                query = query.after(next);
            }
        }
        Ok(found)
    }

    /// Delete a font by its short name, or the file `file` of it. When something uses it, nothing happens unless `also_used`: then
    /// that is as it was from the start.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::NotFound`] when there's no such font.
    pub async fn remove_font(
        &self,
        caller: &Caller,
        short: &str,
        file: Option<&str>,
        also_used: bool,
    ) -> Result<FontRemoved> {
        let used = until_written!(async {
            let access = Access::load(self.storage, caller).await?;
            access.check_design(Action::DeleteFont)?;
            let (before, row) = design::load(self.storage).await?;
            let after = before.without_font(short, file).ok_or(Error::NotFound)?;
            // With another file of it, the words are still written with it.
            if !also_used && after.fonts().get(short).is_none() {
                let used = self.uses_of(&access, &before, short).await?;
                if !used.is_empty() {
                    return Ok(Some(used));
                }
            }
            self.write(&access, row.as_ref(), &before, &after).await?;
            Ok(None)
        })?;
        Ok(match used {
            Some(used) => FontRemoved::IsUsed(used),
            None => FontRemoved::Gone(Box::new(self.get(caller).await?)),
        })
    }

    /// Write a design, with the files that it starts and stops to use.
    pub(super) async fn write(
        &self,
        access: &Access,
        row: Option<&Record>,
        before: &Design,
        after: &Design,
    ) -> Result<()> {
        let clocks = row.into_iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        let mut builder = ChangeSet::builder(self.host, self.host, hlc, access.actor(), self.host.origin())?;
        design::save(&mut builder, row, after)?;
        let keys = |design: &Design| design.fonts().keys().cloned().collect::<BTreeSet<FileKey>>();
        let (had, has) = (keys(before), keys(after));
        for key in has.difference(&had) {
            builder.take(key.clone(), None);
        }
        for key in had.difference(&has) {
            builder.leave(key.clone());
        }
        match self.storage.apply(&builder.build()).await {
            // Both wrote the first one.
            Err(Error::Duplicate { .. }) => {
                Err(conflict(Kind::Option, row.map_or_else(|| access.user(), |row| row.id)))
            }
            done => done.map(|_| ()),
        }
    }
}

fn has_look(record: &Record, is_it: &impl Fn(&str) -> bool) -> bool {
    let Some(Scalar::Json(fields)) = record.get("fields") else {
        return false;
    };
    any_look(&fields[CONTENT], is_it)
}
