//! Who may do what with menus (record 0013, decisions 11 and 12).
//!
//! A menu belongs to everyone, like a page that somebody else wrote. So it takes the rights for the pages of others:
//! editors and administrators have them. An AI tool may do what its person may, and what its connection was given.

use super::{Access, Action, FOR_PEOPLE, Refusal, Through, not_given};
use crate::{Error, Id, Result};

/// The right to change the draft of a menu.
pub const EDIT: &str = "edit_others_pages";
/// The right to publish a menu, and to choose where it shows.
pub const PUBLISH: &str = "publish_pages";
/// The right to move a menu to the trash and back, and to delete it.
pub const DELETE: &str = "delete_others_pages";

impl Access {
    /// Whether the caller may do `action`, one of [`Action::MENUS`], with the menu `id`, or with any. The one place that
    /// decides it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_menu(&self, action: Action, id: Option<Id>) -> Result<()> {
        match self.why_not_menu(action) {
            None => Ok(()),
            Some(reason) => Err(self.refuse_menu(action, id, reason)),
        }
    }

    /// Whether the caller may do `action`, which changes what visitors see at once. That takes the right to publish too,
    /// and for an AI tool the permission as well.
    pub(crate) fn check_seen_menu(&self, action: Action, id: Id) -> Result<()> {
        self.check_menu(action, Some(id))?;
        let reason = self
            .why_not_person_menu(Action::PublishMenu)
            .or_else(|| match &self.caller.through {
                Through::Ai(connection) => self.why_not_live(connection, "visitors see it"),
                _ => None,
            });
        match reason {
            None => Ok(()),
            Some(reason) => {
                let mut allowed = self.allowed_with_menus();
                allowed.retain(|other| *other != action);
                Err(self.menu_refusal(action, Some(id), reason, allowed))
            }
        }
    }

    /// Whether the caller may take back that it made a menu, which moves it to the trash. As with entries, an AI tool
    /// that may write may do that without the permission for the trash.
    pub(crate) fn check_undo_making_menu(&self, id: Id) -> Result<()> {
        let action = Action::TrashMenu;
        let reason = self
            .why_not_person_menu(action)
            .or_else(|| self.why_not_menu(Action::ChangeMenu));
        reason.map_or(Ok(()), |reason| Err(self.refuse_menu(action, Some(id), reason)))
    }

    /// A refusal for a reason of an operation's own.
    pub(crate) fn refuse_menu(&self, action: Action, id: Option<Id>, reason: String) -> Error {
        self.menu_refusal(action, id, reason, self.allowed_with_menus())
    }

    fn menu_refusal(&self, action: Action, id: Option<Id>, reason: String, allowed: Vec<Action>) -> Error {
        Error::Refused(Box::new(Refusal {
            action,
            entry: id,
            actor: self.actor(),
            reason,
            allowed,
        }))
    }

    /// Everything the caller may do with menus.
    #[must_use]
    pub fn allowed_with_menus(&self) -> Vec<Action> {
        let may = |action: &Action| self.why_not_menu(*action).is_none();
        Action::MENUS.into_iter().filter(may).collect()
    }

    fn why_not_menu(&self, action: Action) -> Option<String> {
        // The person first: an AI tool never has more rights than the one it acts for.
        self.why_not_person_menu(action)
            .or_else(|| self.why_not_connection_menu(action))
    }

    /// Why the person may not, whichever way they ask.
    fn why_not_person_menu(&self, action: Action) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let needed: &[&str] = match action {
            Action::UseMenu | Action::ChangeMenu | Action::DiscardMenu => &[EDIT],
            Action::PublishMenu => &[EDIT, PUBLISH],
            Action::TrashMenu | Action::RestoreMenu | Action::DeleteMenu => &[EDIT, DELETE],
            // Not about menus, so nobody may.
            _ => &[""],
        };
        let missing = needed.iter().find(|one| !self.capabilities.contains(**one))?;
        Some(format!(
            "it needs the capability `{missing}`, which none of your roles has"
        ))
    }

    /// Why an AI tool may not, whoever it acts for.
    fn why_not_connection_menu(&self, action: Action) -> Option<String> {
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if action.is_for_people() {
            return Some(FOR_PEOPLE.into());
        }
        if action == Action::PublishMenu && !self.ai_may_publish {
            return Some("this site doesn't let AI tools publish. A person can publish the draft".into());
        }
        let missing = connection.may.missing(action)?;
        Some(not_given(&connection.tool, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{access, ai};
    use super::super::{Action, Permissions, Subject, Through, roles};
    use crate::{Error, Id};

    const MENU: Id = Id::from_bytes([7; 16]);

    #[test]
    fn those_who_edit_all_pages_edit_menus() {
        for (role, _) in roles::BUILT_IN {
            let allowed = access(role, Through::Dashboard, true).allowed_with_menus();
            let expected: &[Action] = match role {
                "administrator" | "editor" => &Action::MENUS,
                _ => &[],
            };
            assert_eq!(allowed, expected, "{role}");
        }
    }

    /// Decision 12, for every role and every set of permissions.
    #[test]
    fn an_ai_tool_does_with_menus_what_its_person_and_its_connection_may() {
        for (role, _) in roles::BUILT_IN {
            let person = access(role, Through::Dashboard, true).allowed_with_menus();
            for bits in 0_u8..128 {
                let may = Permissions {
                    read: bits & 1 != 0,
                    write: bits & 2 != 0,
                    trash: bits & 4 != 0,
                    types: bits & 8 != 0,
                    upload: bits & 16 != 0,
                    templates: false,
                    css: false,
                    plugins: false,
                    publish: bits & 32 != 0,
                };
                let site = bits & 64 != 0;
                let access = access(role, ai(may), site);
                for action in Action::MENUS {
                    let given = may.read
                        && match action {
                            Action::UseMenu => true,
                            Action::ChangeMenu => may.write,
                            Action::PublishMenu => may.publish && site,
                            Action::TrashMenu | Action::RestoreMenu => may.trash,
                            _ => false,
                        };
                    let expected = given && person.contains(&action);
                    let row = format!("{role} {action} {may:?} {site}");
                    assert_eq!(access.check_menu(action, None).is_ok(), expected, "{row}");
                    let seen = access.check_seen_menu(action, MENU).is_ok();
                    assert_eq!(seen, expected && may.publish && site, "{row}");
                }
                let may_undo = may.read && may.write && person.contains(&Action::TrashMenu);
                assert_eq!(access.check_undo_making_menu(MENU).is_ok(), may_undo, "{role} {may:?}");
            }
        }
    }

    #[test]
    fn a_refusal_says_what_it_was_about() {
        let access = access("editor", ai(Permissions::default()), true);
        let Err(Error::Refused(refusal)) = access.check_menu(Action::PublishMenu, Some(MENU)) else {
            panic!("it was allowed")
        };
        assert_eq!(refusal.entry, Some(MENU));
        let says = refusal.to_string();
        assert!(says.starts_with("you can't publish this menu: "), "{says}");
        assert!(says.contains("Claude wasn't given permission to publish"), "{says}");
    }

    #[test]
    fn a_menu_is_never_checked_as_an_entry() {
        let access = access("administrator", Through::Dashboard, true);
        for action in Action::MENUS {
            assert!(access.check(action, &Subject::of_type("page")).is_err());
        }
        for action in Action::ALL.into_iter().chain(Action::PICTURES) {
            assert!(access.check_menu(action, None).is_err());
        }
    }
}
