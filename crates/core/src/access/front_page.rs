//! Who may do what with the front page (record 0017). Whoever writes can see what it shows, because that says where their
//! pages are. Choosing takes the right to change the site's settings, and of an AI tool everything that publishing takes:
//! visitors see it at once, or as soon as anybody publishes the page.

use super::{Access, Action, Refusal, Through, roles};
use crate::{Error, Result};

/// Either of these lets somebody see it.
const SEE: [&str; 2] = ["edit_posts", "edit_pages"];

impl Access {
    /// Whether the caller may do `action`, one of [`Action::FRONT_PAGE`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_front_page(&self, action: Action) -> Result<()> {
        let Some(reason) = self.why_not_front_page(action) else {
            return Ok(());
        };
        Err(Error::Refused(Box::new(Refusal {
            action,
            entry: None,
            actor: self.actor(),
            reason,
            allowed: self.allowed_with_front_page(),
        })))
    }

    /// Everything the caller may do with it.
    #[must_use]
    pub fn allowed_with_front_page(&self) -> Vec<Action> {
        let may = |action: &Action| self.why_not_front_page(*action).is_none();
        Action::FRONT_PAGE.into_iter().filter(may).collect()
    }

    fn why_not_front_page(&self, action: Action) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let changes = match action {
            Action::UseFrontPage => false,
            Action::ChangeFrontPage => true,
            // Not about this, so nobody may.
            _ => return Some("that isn't done with the front page".into()),
        };
        let manages = self.has(roles::MANAGE_OPTIONS);
        if changes && !manages {
            let needed = roles::MANAGE_OPTIONS;
            return Some(format!(
                "it needs the capability `{needed}`, which none of your roles has"
            ));
        }
        if !manages && !SEE.into_iter().any(|capability| self.has(capability)) {
            return Some("it's for those who write on this site, and none of your roles does".into());
        }
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if changes && !self.ai_may_publish {
            return Some("visitors see it at once, and this site doesn't let AI tools publish. A person can".into());
        }
        let missing = connection.may.missing(action)?;
        Some(super::not_given(&connection.tool, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{access, ai};
    use super::super::{Action, Permissions, Through, roles};

    #[test]
    fn those_who_write_see_it_and_administrators_choose() {
        let everything = Permissions {
            read: true,
            write: true,
            trash: true,
            types: true,
            upload: true,
            publish: true,
            templates: true,
            css: true,
            plugins: true,
        };
        for (role, _) in roles::BUILT_IN {
            let expected: &[Action] = match role {
                "administrator" => &Action::FRONT_PAGE,
                "editor" | "author" | "contributor" => &[Action::UseFrontPage],
                _ => &[],
            };
            let person = access(role, Through::Dashboard, true);
            assert_eq!(person.allowed_with_front_page(), expected, "{role}");
            let tool = access(role, ai(everything), true);
            assert_eq!(tool.allowed_with_front_page(), expected, "{role}");
            // Without publishing, on the site or for the connection, it only sees it.
            let only = &expected[..expected.len().min(1)];
            assert_eq!(access(role, ai(everything), false).allowed_with_front_page(), only);
            let careful = Permissions {
                publish: false,
                ..everything
            };
            assert_eq!(access(role, ai(careful), true).allowed_with_front_page(), only);
        }
    }
}
