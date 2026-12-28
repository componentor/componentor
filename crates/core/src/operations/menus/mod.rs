//! Menus: what people and AI tools can do with them (record 0013).
//!
//! | Module | What it does |
//! |---|---|
//! | `input` | reads what callers send |
//! | `view` | a menu as someone sees it, with what its items lead to |
//! | `change` | making a menu, changing its draft, and publishing it |
//! | `trash` | the trash, and deleting for good |
//! | `place` | where menus show |
//! | `undo` | what was done to a menu, and taking it back |
//! | `news` | what others hear about a change |
//!
//! Each operation reads the menu, works out how it will be, and writes the whole row. Two people who write at the same
//! moment do it one after the other: the second one starts over with what the first one made.

mod change;
mod input;
mod news;
mod place;
mod trash;
mod undo;
mod view;

pub use input::{ItemEdit, MenuEdit, NewMenu};
pub use news::MenuNews;
pub use place::{Chosen, LocationView};
pub use undo::{MenuChange, Summary};
pub use view::{LeadsTo, LeftOut, MenuCalled, MenuDetails, MenuView, ShownIn, Version};

use super::Host;
use crate::access::{Access, Action, Caller};
use crate::content::Menu;
use crate::content::menu::Placement;
use crate::ports::{Clock, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{Actor, ChangeSet, ChangeSetBuilder, Error, Guard, Id, Query, Result, Timestamp};

/// The operations on menus.
#[derive(Debug)]
pub struct Menus<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// A menu as it was read.
struct Loaded {
    menu: Menu,
    record: Record,
}

impl Loaded {
    fn from(record: Record) -> Result<Self> {
        Ok(Self {
            menu: Menu::from_record(&record)?,
            record,
        })
    }

    fn not_in_trash(&self) -> Result<()> {
        if self.menu.trashed_at.is_some() {
            return Err(Error::Invalid("it's in the trash. Restore it first".into()));
        }
        Ok(())
    }
}

impl<'a, S: Storage, H: Host> Menus<'a, S, H> {
    /// The operations on the menus in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    async fn access(&self, caller: &Caller) -> Result<Access> {
        Access::load(self.storage, caller).await
    }

    /// The menu `id`, when the caller may do `action` with it. Whoever may not see menus isn't told whether it's there.
    async fn load_for(&self, caller: &Caller, id: Id, action: Action) -> Result<(Access, Loaded)> {
        let access = self.access(caller).await?;
        access.check_menu(Action::UseMenu, None)?;
        let record = self.storage.load(Kind::Menu, id).await?.ok_or(Error::NotFound)?;
        access.check_menu(action, Some(id))?;
        Ok((access, Loaded::from(record)?))
    }

    /// The menu as it was at a version.
    async fn at_version(&self, id: Id, number: u64) -> Result<Option<Menu>> {
        let kept = self.storage.revision(Kind::Menu, id, number).await?;
        kept.map(|kept| Menu::from_record(&Record::from_snapshot(&kept.snapshot)?))
            .transpose()
    }

    /// The menu as somebody saw it, who sends its version along.
    async fn seen(&self, now: &Loaded, version: u64) -> Result<Menu> {
        if version == now.record.version {
            return Ok(now.menu.clone());
        }
        let seen = self.at_version(now.menu.id, version).await?;
        seen.ok_or_else(|| Error::ReadAgain("there's no such version of this menu. Read it again".into()))
    }

    /// A menu as it was at `seen`, for whoever looks at menus.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus, [`Error::NotFound`] when there's no such menu, and
    /// [`Error::ReadAgain`] when it has no such version.
    pub async fn as_seen(&self, caller: &Caller, id: Id, seen: u64) -> Result<Menu> {
        let (_, now) = self.load_for(caller, id, Action::UseMenu).await?;
        self.seen(&now, seen).await
    }

    async fn placements(&self) -> Result<Vec<Placement>> {
        let rows = crate::content::all(self.storage, Query::new(Kind::MenuLocation)).await?;
        rows.iter().map(Placement::from_record).collect()
    }

    /// A changeset by `actor`, after everything on `rows`.
    fn builder<'b>(
        &self,
        actor: Actor,
        rows: impl IntoIterator<Item = &'b Record>,
    ) -> Result<ChangeSetBuilder<'_, H, H>> {
        let clocks = rows.into_iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        ChangeSet::builder(self.host, self.host, hlc, actor, self.host.origin())
    }

    /// Write `after` over `before`, and give it as it is then. Nothing is written when they are the same.
    async fn write(&self, access: &Access, before: &Loaded, after: &Menu, action: &str) -> Result<MenuDetails> {
        self.write_if(access, before, after, action, None).await
    }

    /// The same, as long as what `guard` looks at is still so.
    async fn write_if(
        &self,
        access: &Access,
        before: &Loaded,
        after: &Menu,
        action: &str,
        guard: Option<Guard>,
    ) -> Result<MenuDetails> {
        if *after == before.menu {
            return self.details(access, before).await;
        }
        let mut builder = self.builder(access.actor(), [&before.record])?;
        builder.does(after.id, action);
        builder.update(&before.record, after.write_into(before.record.clone()))?;
        if let Some(guard) = guard {
            builder.require(guard)?;
        }
        self.finish(access, builder).await
    }

    /// Write the menu that is in `builder`, and give it as it is then.
    async fn finish(&self, access: &Access, builder: ChangeSetBuilder<'_, H, H>) -> Result<MenuDetails> {
        let mut writes = builder.writes().iter().map(|write| &write.record);
        let written = writes.find(|record| record.kind == Kind::Menu).cloned();
        let written = Loaded::from(written.ok_or(Error::NotFound)?)?;
        self.storage.apply(&builder.build()).await?;
        self.details(access, &written).await
    }

    fn now(&self) -> Timestamp {
        Clock::now(self.host)
    }
}

/// The rows that say this menu was chosen for a location.
fn chosen_in(id: Id) -> Query {
    Query::new(Kind::MenuLocation).column_eq("menu_id", Scalar::Id(id))
}

/// Somebody else has changed the same since.
fn changed_since() -> Error {
    Error::ReadAgain("someone else has changed the same item since. Read the menu again".into())
}
