//! Who may do what (record 0002, decision 5, and record 0006, decisions 11 to 16).
//!
//! Every operation asks one function, [`Access::check`]. It answers for people and for AI tools:
//!
//! - A person may do what the capabilities of their roles say. They are read from storage for every
//!   operation, so a role that is taken away is gone at once.
//! - An AI tool acts for a person. It may do what that person may, **and** what the connection was given, and
//!   never what [`Action::is_for_people`] lists.
//!
//! Whoever builds a [`Caller`] vouches for it. The core believes what it says about the user and the
//! connection, so only sign-in may make one.

pub mod design;
mod front_page;
mod icons;
pub mod identities;
pub mod menus;
mod pictures;
pub mod roles;
mod search;
#[cfg(test)]
mod tests;
pub mod users;

pub use pictures::{PictureSubject, UPLOAD};

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{Value as Json, json};

use crate::content::{PostStatus, all, template};
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::{Actor, Error, Filter, Id, Query, Result, Target};

/// The site option that lets AI tools publish, when their connection may too (record 0005, question 1).
pub const AI_MAY_PUBLISH: &str = "ai_may_publish";

/// Why no AI tool may do some things.
const FOR_PEOPLE: &str = "AI tools can't do it, whoever connected them. A person can, in the dashboard";

fn not_given(tool: &str, missing: &str) -> String {
    format!("{tool} wasn't given permission to {missing}. The person who connected it can change that")
}

/// What someone wants to do with an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// List and search entries.
    Find,
    /// Read what is published. For an entry that isn't, its working copy.
    Read,
    /// Read the working copy of an entry and its history.
    History,
    /// See how the working copy will look.
    Preview,
    /// Make an entry. It starts as a draft.
    Create,
    /// Change the working copy.
    Edit,
    /// Throw the working copy away.
    Discard,
    /// Put the working copy live.
    Publish,
    /// Take an entry off the site.
    Unpublish,
    /// Move an entry to the trash.
    Trash,
    /// Take an entry out of the trash.
    Restore,
    /// Delete an entry for good.
    Delete,
    /// Make a content type, with its fields. This and the next four aren't about an entry, so they are in [`Action::TYPES`].
    CreateType,
    /// Change the draft of a content type and its fields.
    ChangeType,
    /// Throw that draft away.
    DiscardType,
    /// Put that draft live, for every entry of the type at once.
    PublishType,
    /// Delete a content type that has no entries.
    DeleteType,
    /// See the pictures in the library, and put them in what one writes. This and the rest are about pictures, so
    /// they are in [`Action::PICTURES`].
    UsePicture,
    /// Add a picture to the library.
    UploadPicture,
    /// Change a picture's name and what describes it, and fetch its original.
    ChangePicture,
    /// Give a picture another file, or an earlier one.
    ReplacePicture,
    /// Move a picture to the trash.
    TrashPicture,
    /// Take a picture out of the trash.
    RestorePicture,
    /// Delete a picture for good.
    DeletePicture,
    /// See the menus, their drafts and their history. This and the rest are about menus, so they are in
    /// [`Action::MENUS`].
    UseMenu,
    /// Make a menu, and change its draft.
    ChangeMenu,
    /// Throw the draft of a menu away.
    DiscardMenu,
    /// Put the draft of a menu live, and choose where it shows.
    PublishMenu,
    /// Move a menu to the trash.
    TrashMenu,
    /// Take a menu out of the trash.
    RestoreMenu,
    /// Delete a menu for good.
    DeleteMenu,
    /// See the icon sets, and put icons in what one makes. This and the rest are about icons, so they are in
    /// [`Action::ICONS`].
    UseIcon,
    /// Bring icons, in a new set or in one that is there.
    AddIcon,
    /// Give a set another name.
    ChangeIcon,
    /// Delete an icon or a set for good.
    DeleteIcon,
    /// See the design of the site, and use it. This and the next five are in [`Action::DESIGN`].
    UseDesign,
    /// Change the design, which every page shows at once.
    ChangeDesign,
    /// Write CSS for a page or for an element, in a draft.
    WriteCss,
    /// Change the CSS of the whole site, which every page has at once.
    ChangeSiteCss,
    /// Bring a font. Nothing looks different until somebody chooses it.
    AddFont,
    /// Delete a font for good.
    DeleteFont,
    /// See what the front page of the site shows. This and the next are in [`Action::FRONT_PAGE`].
    UseFrontPage,
    /// Choose what the front page shows, which visitors see at once.
    ChangeFrontPage,
    /// See what the site says to search engines. This and the next are in [`Action::SEARCH_ENGINES`].
    UseSearchEngines,
    /// Change what the site says to search engines, which the whole site does at once.
    ChangeSearchEngines,
}

impl Action {
    /// Every action on entries.
    pub const ALL: [Self; 12] = [
        Self::Find,
        Self::Read,
        Self::History,
        Self::Preview,
        Self::Create,
        Self::Edit,
        Self::Discard,
        Self::Publish,
        Self::Unpublish,
        Self::Trash,
        Self::Restore,
        Self::Delete,
    ];

    /// Every action on pictures.
    pub const PICTURES: [Self; 7] = [
        Self::UsePicture,
        Self::UploadPicture,
        Self::ChangePicture,
        Self::ReplacePicture,
        Self::TrashPicture,
        Self::RestorePicture,
        Self::DeletePicture,
    ];

    /// Every action on menus.
    pub const MENUS: [Self; 7] = [
        Self::UseMenu,
        Self::ChangeMenu,
        Self::DiscardMenu,
        Self::PublishMenu,
        Self::TrashMenu,
        Self::RestoreMenu,
        Self::DeleteMenu,
    ];

    /// Every action on content types.
    pub const TYPES: [Self; 5] = [
        Self::CreateType,
        Self::ChangeType,
        Self::DiscardType,
        Self::PublishType,
        Self::DeleteType,
    ];

    /// Every action on icons.
    pub const ICONS: [Self; 4] = [Self::UseIcon, Self::AddIcon, Self::ChangeIcon, Self::DeleteIcon];
    /// Every action on the design.
    pub const DESIGN: [Self; 6] = [
        Self::UseDesign,
        Self::ChangeDesign,
        Self::WriteCss,
        Self::ChangeSiteCss,
        Self::AddFont,
        Self::DeleteFont,
    ];

    /// Every action on what the front page shows.
    pub const FRONT_PAGE: [Self; 2] = [Self::UseFrontPage, Self::ChangeFrontPage];
    /// Every action on what the site says to search engines.
    pub const SEARCH_ENGINES: [Self; 2] = [Self::UseSearchEngines, Self::ChangeSearchEngines];

    /// The name in history, errors and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Find => "find",
            Self::Read => "read",
            Self::History => "history",
            Self::Preview => "preview",
            Self::Create => "create",
            Self::Edit => "edit",
            Self::Discard => "discard",
            Self::Publish => "publish",
            Self::Unpublish => "unpublish",
            Self::Trash => "trash",
            Self::Restore => "restore",
            Self::Delete => "delete",
            Self::CreateType => "create_type",
            Self::ChangeType => "change_type",
            Self::DiscardType => "discard_type",
            Self::PublishType => "publish_type",
            Self::DeleteType => "delete_type",
            Self::UsePicture => "use_picture",
            Self::UploadPicture => "upload_picture",
            Self::ChangePicture => "change_picture",
            Self::ReplacePicture => "replace_picture",
            Self::TrashPicture => "trash_picture",
            Self::RestorePicture => "restore_picture",
            Self::DeletePicture => "delete_picture",
            Self::UseMenu => "use_menu",
            Self::ChangeMenu => "change_menu",
            Self::DiscardMenu => "discard_menu",
            Self::PublishMenu => "publish_menu",
            Self::TrashMenu => "trash_menu",
            Self::RestoreMenu => "restore_menu",
            Self::DeleteMenu => "delete_menu",
            Self::UseIcon => "use_icon",
            Self::AddIcon => "add_icon",
            Self::ChangeIcon => "change_icon",
            Self::DeleteIcon => "delete_icon",
            Self::UseDesign => "use_design",
            Self::ChangeDesign => "change_design",
            Self::WriteCss => "write_css",
            Self::ChangeSiteCss => "change_site_css",
            Self::AddFont => "add_font",
            Self::DeleteFont => "delete_font",
            Self::UseFrontPage => "use_front_page",
            Self::ChangeFrontPage => "change_front_page",
            Self::UseSearchEngines => "use_search_engines",
            Self::ChangeSearchEngines => "change_search_engines",
        }
    }

    /// Whether no AI tool may do it, whoever connected it (record 0006, decision 13).
    ///
    /// Discarding is here too: it throws away everybody's changes at once, and an AI tool can undo its own. So is
    /// giving a picture another file, because every page that shows it changes at once, without a draft. Publishing a changed
    /// content type is here because it can take fields away from entries that others wrote.
    #[must_use]
    pub const fn is_for_people(self) -> bool {
        matches!(
            self,
            Self::Delete
                | Self::Discard
                | Self::ReplacePicture
                | Self::DeletePicture
                | Self::DiscardMenu
                | Self::DeleteMenu
                | Self::DeleteIcon
                | Self::ChangeDesign
                | Self::DeleteFont
                | Self::DiscardType
                | Self::PublishType
                | Self::DeleteType
        )
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a connected AI tool was given (record 0006, decision 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Each is a switch that the owner sees.
pub struct Permissions {
    /// Read content, also drafts.
    pub read: bool,
    /// Write in drafts, and make new ones.
    pub write: bool,
    /// Move to the trash and back. What is live also takes `publish`.
    pub trash: bool,
    /// Make content types, with their fields.
    pub types: bool,
    /// Add pictures to the library (record 0009, decision 22), and fonts to the site.
    pub upload: bool,
    /// Work on templates, which are around every page (record 0005, step 6). What it may do with them is what it may do with
    /// other content.
    pub templates: bool,
    /// Write CSS. In a draft that is all it takes, and for the whole site it takes `publish` too.
    pub css: bool,
    /// Use what plugins have in the API, such as the orders of a shop (record 0019, decision 21). Whoever reads there needs `read`
    /// too, and whoever changes something `write`. The core has none of it, so the site asks.
    pub plugins: bool,
    /// Publish, if the site's setting allows it too.
    pub publish: bool,
}

impl Default for Permissions {
    /// What is on from the start.
    fn default() -> Self {
        Self {
            read: true,
            write: true,
            trash: false,
            types: false,
            upload: false,
            templates: false,
            css: false,
            plugins: false,
            publish: false,
        }
    }
}

impl Permissions {
    /// What `action` takes that wasn't given, in words. `None` when it may be done.
    ///
    /// Everything that is done to an entry gives the entry back, so it takes the permission to read too.
    const fn missing(self, action: Action) -> Option<&'static str> {
        let (given, name) = match action {
            Action::Find
            | Action::Read
            | Action::History
            | Action::Preview
            | Action::UsePicture
            | Action::UseMenu
            | Action::UseIcon
            | Action::UseDesign
            | Action::UseFrontPage
            | Action::UseSearchEngines => (true, ""),
            // The only two that give nothing back which the tool didn't send.
            Action::Create if self.write => return None,
            Action::CreateType if self.types => return None,
            Action::ChangeType => (self.types, "make content types"),
            Action::Create | Action::Edit | Action::ChangePicture | Action::ChangeMenu | Action::ChangeIcon => {
                (self.write, "write in drafts")
            }
            Action::CreateType => (false, "make content types"),
            Action::Trash
            | Action::Restore
            | Action::TrashPicture
            | Action::RestorePicture
            | Action::TrashMenu
            | Action::RestoreMenu => (self.trash, "move things to the trash and back"),
            Action::Publish
            | Action::Unpublish
            | Action::PublishMenu
            | Action::ChangeFrontPage
            | Action::ChangeSearchEngines => (self.publish, "publish"),
            Action::UploadPicture | Action::AddIcon | Action::AddFont => (self.upload, "upload pictures and fonts"),
            Action::WriteCss => (self.css, "write CSS"),
            // Visitors see it at once.
            Action::ChangeSiteCss if self.css => (self.publish, "publish"),
            Action::ChangeSiteCss => (false, "write CSS"),
            Action::Discard
            | Action::Delete
            | Action::ReplacePicture
            | Action::DeletePicture
            | Action::DiscardMenu
            | Action::DeleteMenu
            | Action::DeleteIcon
            | Action::ChangeDesign
            | Action::DeleteFont
            | Action::DiscardType
            | Action::PublishType
            | Action::DeleteType => (false, "do that"),
        };
        match (given, self.read) {
            (false, _) => Some(name),
            (true, false) => Some("read content"),
            (true, true) => None,
        }
    }
}

/// A connected AI tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The connection's id, at most 191 characters. Its changes are found by it.
    pub id: String,
    /// The tool as people know it, such as `Claude`. At most 64 characters.
    pub tool: String,
    /// What it was given.
    pub may: Permissions,
}

/// What a person works through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Through {
    /// The dashboard. What someone saves there in one go counts as one version.
    Dashboard,
    /// A program of their own that uses the API, by its name. At most 64 characters.
    Program(String),
    /// An AI tool.
    Ai(Connection),
    /// A plugin that they use on this site right now. Both names have at most 64 characters.
    Plugin {
        /// Its name in addresses.
        slug: String,
        /// Its name as people know it.
        name: String,
    },
}

/// Who is calling. Only sign-in makes one, after it has checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// The person, or the one an AI tool acts for.
    pub user: Id,
    /// What they work through.
    pub through: Through,
}

/// The entry someone wants to do something with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    /// The entry, if there is one yet.
    pub id: Option<Id>,
    /// Its post type.
    pub post_type: String,
    /// Its status.
    pub status: PostStatus,
    /// Its author.
    pub author: Option<Id>,
}

impl Subject {
    /// Any entry of a post type, for finding and creating.
    #[must_use]
    pub fn of_type(post_type: &str) -> Self {
        Self {
            id: None,
            post_type: post_type.to_owned(),
            status: PostStatus::Draft,
            author: None,
        }
    }
}

/// Why something was refused, and what is allowed instead. Everything a log needs is here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// What was asked for.
    pub action: Action,
    /// The entry, if it was about one.
    pub entry: Option<Id>,
    /// Who asked.
    pub actor: Actor,
    /// Why not.
    pub reason: String,
    /// What the same caller may do with it.
    pub allowed: Vec<Action>,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let with_types = match self.action {
            Action::CreateType => Some("make"),
            Action::ChangeType => Some("change"),
            Action::DiscardType => Some("throw away the draft of"),
            Action::PublishType => Some("publish"),
            Action::DeleteType => Some("delete"),
            _ => None,
        };
        if let Some(verb) = with_types {
            return write!(f, "you can't {verb} a content type: {}", self.reason);
        }
        let what = self.action.as_str();
        match what.split_once('_') {
            _ if self.action == Action::WriteCss => write!(f, "you can't write CSS here: {}. ", self.reason)?,
            _ if self.action == Action::ChangeSiteCss => {
                write!(f, "you can't change the CSS of the site: {}. ", self.reason)?;
            }
            Some((verb, thing)) => write!(f, "you can't {verb} this {thing}: {}. ", self.reason)?,
            None => write!(f, "you can't {what} this: {}. ", self.reason)?,
        }
        if self.allowed.is_empty() {
            return f.write_str("Nothing is allowed here");
        }
        let names: Vec<_> = self.allowed.iter().map(|action| action.as_str()).collect();
        write!(f, "Allowed here: {}", names.join(", "))
    }
}

impl Refusal {
    /// The refusal as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "action": self.action.as_str(),
            "reason": self.reason,
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Vec<_>>(),
        })
    }
}

/// What one caller may do right now.
#[derive(Debug, Clone)]
pub struct Access {
    caller: Caller,
    active: bool,
    capabilities: BTreeSet<String>,
    /// Whether the site lets AI tools publish. Only asked for when the caller is one.
    ai_may_publish: bool,
}

impl Access {
    /// Read what `caller` may do.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails, or when the caller's names are empty or too long.
    pub async fn load<S: Storage>(storage: &S, caller: &Caller) -> Result<Self> {
        let names: &[(&str, usize)] = match &caller.through {
            Through::Dashboard => &[],
            Through::Program(name) => &[(name, 64)],
            Through::Ai(connection) => &[(&connection.id, 191), (&connection.tool, 64)],
            Through::Plugin { slug, name } => &[(slug, 64), (name, 64)],
        };
        for (name, most) in names {
            if name.trim().is_empty() || name.chars().count() > *most || name.chars().any(char::is_control) {
                return Err(Error::Invalid(format!(
                    "the name of a tool or connection has 1 to {most} characters"
                )));
            }
        }
        let user = storage.load(Kind::User, caller.user).await?;
        let active = user.as_ref().is_some_and(users::is_active);

        let roles = Query::new(Kind::UserRole).column_eq("user_id", Scalar::Id(caller.user));
        let roles = all(storage, roles).await?;
        let roles: Vec<Scalar> = roles.iter().filter_map(|role| role.get("role_id").cloned()).collect();
        let grants = Query::new(Kind::RoleCapability).filter(Filter::In {
            target: Target::Column("role_id".into()),
            values: roles,
        });
        let capabilities = all(storage, grants)
            .await?
            .iter()
            .filter_map(|grant| match grant.get("capability") {
                Some(Scalar::Text(name)) => Some(name.clone()),
                _ => None,
            })
            .collect();

        let ai_may_publish = if let Through::Ai(_) = &caller.through {
            let setting = Query::new(Kind::Option).column_eq("name", Scalar::Text(AI_MAY_PUBLISH.into()));
            let setting = storage.query(&setting.limit(1)).await?.records.pop();
            setting.is_some_and(|option| option.get("value") == Some(&Scalar::Json(Json::Bool(true))))
        } else {
            false
        };
        Ok(Self {
            caller: caller.clone(),
            active,
            capabilities,
            ai_may_publish,
        })
    }

    /// The person.
    #[must_use]
    pub const fn user(&self) -> Id {
        self.caller.user
    }

    /// Whether the user is still there and has the same capabilities as in `before`.
    #[must_use]
    pub fn is_as_before(&self, before: &Self) -> bool {
        (self.active, &self.capabilities) == (before.active, &before.capabilities)
    }

    /// The switches that let an AI tool publish: the site's own, and the connection's. It takes both. `None` for a
    /// person.
    #[must_use]
    pub const fn publishing_switches(&self) -> Option<(bool, bool)> {
        match &self.caller.through {
            Through::Ai(connection) => Some((self.ai_may_publish, connection.may.publish)),
            _ => None,
        }
    }

    /// Whether an AI tool is calling.
    #[must_use]
    pub const fn is_ai(&self) -> bool {
        matches!(self.caller.through, Through::Ai(_))
    }

    /// Whether it's a person in the dashboard, whose saves in one go are one version.
    #[must_use]
    pub const fn is_dashboard(&self) -> bool {
        matches!(self.caller.through, Through::Dashboard)
    }

    /// Who makes the changes, as history remembers it.
    #[must_use]
    pub fn actor(&self) -> Actor {
        match &self.caller.through {
            Through::Dashboard => Actor::user(self.caller.user).through("dashboard"),
            Through::Program(name) => Actor::user(self.caller.user).through(name),
            Through::Ai(connection) => Actor::ai(&connection.id, self.caller.user).through(&connection.tool),
            Through::Plugin { slug, name } => Actor::plugin_for(slug, self.caller.user).through(name),
        }
    }

    /// Whether the caller may do `action` with `subject`. The one place that decides it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check(&self, action: Action, subject: &Subject) -> Result<()> {
        match self.why_not(action, subject) {
            None => Ok(()),
            Some(reason) => Err(self.refuse(action, subject, reason)),
        }
    }

    /// A refusal for a reason of an operation's own.
    pub(crate) fn refuse(&self, action: Action, subject: &Subject, reason: String) -> Error {
        Error::Refused(Box::new(Refusal {
            action,
            entry: subject.id,
            actor: self.actor(),
            reason,
            allowed: self.allowed(subject),
        }))
    }

    /// Everything the caller may do with `subject`.
    #[must_use]
    pub fn allowed(&self, subject: &Subject) -> Vec<Action> {
        let may = |action: &Action| self.why_not(*action, subject).is_none();
        Action::ALL.into_iter().filter(may).collect()
    }

    /// Whether the person has a capability.
    #[must_use]
    pub fn has(&self, capability: &str) -> bool {
        self.active && self.capabilities.contains(capability)
    }

    fn why_not(&self, action: Action, subject: &Subject) -> Option<String> {
        // The person first: an AI tool never has more rights than the one it acts for.
        self.why_not_user(action, subject)
            .or_else(|| self.why_not_tool(action, subject))
    }

    /// Whether the caller may take back that it made the entry `subject`, which moves it to the trash. An AI tool that
    /// may write may do that without the permission for the trash, because that one is about what others made, as with
    /// [uploads](Self::check_undo_upload). Whether the tool made it, and nobody else has had anything to do with it, is
    /// up to the operation.
    pub(crate) fn check_undo_making(&self, subject: &Subject) -> Result<()> {
        let reason = self
            .why_not_user(Action::Trash, subject)
            .or_else(|| self.why_not(Action::Edit, subject));
        match reason {
            None => Ok(()),
            Some(reason) => Err(self.refuse(Action::Trash, subject, reason)),
        }
    }

    /// Why the person may not, whichever way they ask.
    fn why_not_user(&self, action: Action, subject: &Subject) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let mut needed = self.needed(action, subject).into_iter();
        needed
            .find(|capability| !self.capabilities.contains(capability))
            .map(|missing| format!("it needs the capability `{missing}`, which none of your roles has"))
    }

    /// Why an AI tool may not, whoever it acts for.
    fn why_not_tool(&self, action: Action, subject: &Subject) -> Option<String> {
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if action.is_for_people() {
            return Some(FOR_PEOPLE.into());
        }
        if subject.post_type == template::TYPE && !connection.may.templates {
            return Some(not_given(&connection.tool, "work on templates"));
        }
        // The site before the connection: while the site says no, no connection can be given it.
        if matches!(action, Action::Publish | Action::Unpublish) && !self.ai_may_publish {
            return Some("this site doesn't let AI tools publish. A person can publish the draft".into());
        }
        if let Some(missing) = connection.may.missing(action) {
            return Some(not_given(&connection.tool, missing));
        }
        // Moving a live entry to the trash takes it off the site, so it needs what unpublishing needs.
        if action == Action::Trash && subject.status.is_live() {
            return self.why_not_live(connection, "it's live");
        }
        None
    }

    /// Why an AI tool may not change what visitors see at once. `because` says how it would.
    fn why_not_live(&self, connection: &Connection, because: &str) -> Option<String> {
        if !self.ai_may_publish {
            return Some(format!(
                "{because}, and this site doesn't let AI tools take anything off it. A person can"
            ));
        }
        (!connection.may.publish).then(|| {
            let missing = not_given(&connection.tool, "publish");
            format!("{because}, and taking something off the site needs the same permission as publishing. {missing}")
        })
    }

    /// The capabilities that `action` takes from a person.
    fn needed(&self, action: Action, subject: &Subject) -> Vec<String> {
        let ty = subject.post_type.as_str();
        let mine = subject.id.is_none() || subject.author == Some(self.caller.user);
        let with = |verb: &str| {
            let mut needed = vec![roles::capability(verb, ty)];
            if !mine {
                needed.push(roles::capability(&format!("{verb}_others"), ty));
            }
            match subject.status {
                PostStatus::Publish | PostStatus::Future => {
                    needed.push(roles::capability(&format!("{verb}_published"), ty));
                }
                PostStatus::Private if !mine => needed.push(roles::capability(&format!("{verb}_private"), ty)),
                _ => {}
            }
            needed
        };
        // Visitors see templates only around something else, so nobody may read one by itself either.
        if ty == template::TYPE && Action::ALL.contains(&action) {
            return vec![design::CHANGE.into()];
        }
        match action {
            Action::Find => vec!["read".into()],
            Action::Read if subject.status == PostStatus::Publish => vec!["read".into()],
            Action::Read if subject.status == PostStatus::Private && !mine => {
                vec!["read".into(), roles::capability("read_private", ty)]
            }
            Action::Read | Action::History | Action::Preview | Action::Edit | Action::Discard | Action::Create => {
                with("edit")
            }
            Action::Publish | Action::Unpublish => {
                let mut needed = with("edit");
                needed.push(roles::capability("publish", ty));
                needed
            }
            Action::Trash | Action::Restore | Action::Delete => with("delete"),
            Action::CreateType
            | Action::ChangeType
            | Action::DiscardType
            | Action::PublishType
            | Action::DeleteType => vec![roles::MANAGE_OPTIONS.into()],
            // Pictures, menus, icons, the design, the front page and search engines have rules of their own, in the files
            // called that. As an entry's, nobody may do them.
            Action::UsePicture
            | Action::UploadPicture
            | Action::ChangePicture
            | Action::ReplacePicture
            | Action::TrashPicture
            | Action::RestorePicture
            | Action::DeletePicture
            | Action::UseMenu
            | Action::ChangeMenu
            | Action::DiscardMenu
            | Action::PublishMenu
            | Action::TrashMenu
            | Action::RestoreMenu
            | Action::DeleteMenu
            | Action::UseIcon
            | Action::AddIcon
            | Action::ChangeIcon
            | Action::DeleteIcon
            | Action::UseDesign
            | Action::ChangeDesign
            | Action::WriteCss
            | Action::ChangeSiteCss
            | Action::AddFont
            | Action::DeleteFont
            | Action::UseFrontPage
            | Action::ChangeFrontPage
            | Action::UseSearchEngines
            | Action::ChangeSearchEngines => vec![action.as_str().into()],
        }
    }
}

fn text(record: &Record, name: &str) -> Result<String> {
    match record.get(name) {
        Some(Scalar::Text(text)) => Ok(text.clone()),
        _ => Err(Error::Invalid(format!("a {} has no `{name}`", record.kind))),
    }
}

fn id(record: &Record, name: &str) -> Result<Id> {
    match record.get(name) {
        Some(Scalar::Id(id)) => Ok(*id),
        _ => Err(Error::Invalid(format!("a {} has no `{name}`", record.kind))),
    }
}
