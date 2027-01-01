//! Who may do what with icon sets (record 0014, decision 9).
//!
//! - Those who write can see the icons and use them.
//! - A set belongs to everyone. So bringing icons takes the right to upload files, and the one to change the pages of
//!   others. Editors and administrators have both. Deleting takes the right to delete the pages of others.
//! - An AI tool may do what its person may, and what its connection was given: bringing icons is uploading. Giving an icon
//!   that the site has another drawing, and deleting, are for people, because visitors see it at once.

use super::menus::{DELETE, EDIT};
use super::pictures::{UPLOAD, WRITES};
use super::{Access, Action, FOR_PEOPLE, Refusal, Through, not_given};
use crate::{Error, Id, Result};

impl Access {
    /// Whether the caller may do `action`, one of [`Action::ICONS`], with the icon or the set `id`, or with any. The one
    /// place that decides it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_icon(&self, action: Action, id: Option<Id>) -> Result<()> {
        match self.why_not_icon(action) {
            None => Ok(()),
            Some(reason) => Err(Error::Refused(Box::new(Refusal {
                action,
                entry: id,
                actor: self.actor(),
                reason,
                allowed: self.allowed_with_icons(),
            }))),
        }
    }

    /// Everything the caller may do with icons.
    #[must_use]
    pub fn allowed_with_icons(&self) -> Vec<Action> {
        let may = |action: &Action| self.why_not_icon(*action).is_none();
        Action::ICONS.into_iter().filter(may).collect()
    }

    /// The person first: an AI tool never has more rights than the one it acts for.
    fn why_not_icon(&self, action: Action) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let has = |capability: &&str| self.capabilities.contains(*capability);
        let missing = match action {
            Action::UseIcon => (!WRITES.iter().any(has)).then_some(WRITES[0]),
            Action::AddIcon | Action::ChangeIcon => [UPLOAD, EDIT].into_iter().find(|one| !has(one)),
            Action::DeleteIcon => [UPLOAD, EDIT, DELETE].into_iter().find(|one| !has(one)),
            // Not about icons, so nobody may.
            _ => Some(""),
        };
        if let Some(missing) = missing {
            return Some(format!(
                "it needs the capability `{missing}`, which none of your roles has"
            ));
        }
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if action.is_for_people() {
            return Some(FOR_PEOPLE.into());
        }
        let missing = connection.may.missing(action)?;
        Some(not_given(&connection.tool, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{access, ai};
    use super::super::{Action, Permissions, Through, roles};

    /// Decision 9, for every role and every set of permissions.
    #[test]
    fn each_role_and_each_tool_does_what_the_record_says() {
        for (role, _) in roles::BUILT_IN {
            let person = access(role, Through::Dashboard, true).allowed_with_icons();
            let expected: &[Action] = match role {
                "administrator" | "editor" => &Action::ICONS,
                "subscriber" => &[],
                _ => &[Action::UseIcon],
            };
            assert_eq!(person, expected, "{role}");
            for bits in 0_u8..=255 {
                let may = Permissions {
                    read: bits & 1 != 0,
                    write: bits & 2 != 0,
                    trash: bits & 4 != 0,
                    types: bits & 8 != 0,
                    upload: bits & 16 != 0,
                    publish: bits & 32 != 0,
                    templates: bits & 64 != 0,
                    css: bits & 128 != 0,
                    plugins: false,
                };
                let given = |action: &Action| match action {
                    Action::UseIcon => may.read,
                    Action::AddIcon => may.read && may.upload,
                    Action::ChangeIcon => may.read && may.write,
                    _ => false,
                };
                let expected: Vec<_> = person.iter().copied().filter(given).collect();
                assert_eq!(
                    access(role, ai(may), true).allowed_with_icons(),
                    expected,
                    "{role} {may:?}"
                );
            }
        }
    }
}
