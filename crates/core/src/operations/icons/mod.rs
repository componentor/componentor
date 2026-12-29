//! Icon sets: what people and AI tools can do with them (record 0014).
//!
//! | Module | What it does |
//! |---|---|
//! | `view` | lists the sets, finds icons, and says what they are called |
//! | `add` | brings icons, in a new set or in one that is there |
//! | `remove` | where an icon is used, and deleting it or a whole set |
//! | `news` | what others hear about a change |
//!
//! Whoever brings icons has read the files first, so what gets here is a [`Drawing`](crate::icons::Drawing) already.

mod add;
mod news;
mod remove;
mod view;

pub use add::{Added, IntoSet, LeftOut, NewIcon};
pub use news::IconNews;
pub use remove::Removed;
pub use view::{FoundIcons, IconCalled, SetView};

use super::Host;
use crate::access::{Access, Caller};
use crate::ports::Storage;
use crate::record::Record;
use crate::{ChangeSet, ChangeSetBuilder, Result};

/// The operations on icon sets.
#[derive(Debug)]
pub struct Icons<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

impl<'a, S: Storage, H: Host> Icons<'a, S, H> {
    /// The operations on the icon sets in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    async fn access(&self, caller: &Caller) -> Result<Access> {
        Access::load(self.storage, caller).await
    }

    /// A changeset by whoever `access` is for, after everything on `rows`.
    fn builder<'b>(
        &self,
        access: &Access,
        rows: impl IntoIterator<Item = &'b Record>,
    ) -> Result<ChangeSetBuilder<'_, H, H>> {
        let clocks = rows.into_iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        ChangeSet::builder(self.host, self.host, hlc, access.actor(), self.host.origin())
    }
}
