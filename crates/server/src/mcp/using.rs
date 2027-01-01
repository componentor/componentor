//! Who a tool is used by: a connected AI tool, or one in the browser of somebody who is signed in here (record 0005,
//! decision 39a). Both act for a person, and the core has the same rules for both.

use componentor_core::access::{Caller, Connection as Given, Permissions, Through};
use componentor_core::{Actor, ActorKind, Id};
use laravel::str::Uuid;

use crate::changes;
use crate::connections::Connection;

/// What the history calls a tool in the browser. A page can't find out which one it is.
pub const IN_THE_BROWSER: &str = "Tool in the browser";

pub(super) struct Using<'a> {
    pub caller: Caller,
    pub person: Uuid,
    /// None for a tool in the browser, which has nothing that it can take away with it.
    pub connection: Option<&'a Connection>,
}

impl<'a> Using<'a> {
    pub fn over(connection: &'a Connection) -> Self {
        Self {
            caller: connection.caller(),
            person: connection.person_id,
            connection: Some(connection),
        }
    }

    pub fn in_the_browser_of(person: Uuid) -> Self {
        Self {
            caller: in_the_browser_of(changes::id(person)),
            person,
            connection: None,
        }
    }

    /// Whether something was done over this connection, or by a tool in this person's browser.
    pub fn did(&self, by: &Actor) -> bool {
        let Through::Ai(given) = &self.caller.through else {
            return false;
        };
        by.kind == ActorKind::McpClient && by.id.as_deref() == Some(given.id.as_str())
    }
}

/// Somebody who is signed in, through an AI tool in their own browser.
///
/// They have given it nothing beforehand, as they do for a [`Connection`]. So it may do what they may, except for what no AI tool
/// may do, and publishing only when the site lets AI tools do that. The page asks them first for what isn't in a draft.
pub fn in_the_browser_of(person: Id) -> Caller {
    Caller {
        user: person,
        through: Through::Ai(Given {
            id: format!("browser-{person}"),
            tool: IN_THE_BROWSER.into(),
            may: Permissions {
                read: true,
                write: true,
                trash: true,
                types: true,
                upload: true,
                templates: true,
                css: true,
                plugins: true,
                publish: true,
            },
        }),
    }
}
