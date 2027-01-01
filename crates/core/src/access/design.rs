//! Who may do what with the design of the site (record 0005, decision 40). Whoever writes can see it, because they use
//! its colors. A change shows on every page at once, so it takes a right of its own.

use super::{Access, Action, FOR_PEOPLE, Refusal, Through};
use crate::{Error, Result};

/// The right to change the design.
pub const CHANGE: &str = "edit_theme_options";
/// Either of these lets somebody see it.
const SEE: [&str; 2] = ["edit_posts", "edit_pages"];

impl Access {
    /// Whether the caller may do `action`, one of [`Action::DESIGN`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_design(&self, action: Action) -> Result<()> {
        let Some(reason) = self.why_not_design(action) else {
            return Ok(());
        };
        Err(Error::Refused(Box::new(Refusal {
            action,
            entry: None,
            actor: self.actor(),
            reason,
            allowed: self.allowed_with_design(),
        })))
    }

    /// Everything the caller may do with the design.
    #[must_use]
    pub fn allowed_with_design(&self) -> Vec<Action> {
        let may = |action: &Action| self.why_not_design(*action).is_none();
        Action::DESIGN.into_iter().filter(may).collect()
    }

    fn why_not_design(&self, action: Action) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let has = |capability: &str| self.capabilities.contains(capability);
        match action {
            Action::UseDesign if !SEE.into_iter().any(has) => {
                return Some("it's for those who write on this site, and none of your roles does".into());
            }
            Action::UseDesign => {}
            // Not about the design, so nobody may.
            _ if !Action::DESIGN.contains(&action) => return Some("that isn't done with the design".into()),
            _ if !has(CHANGE) => {
                return Some(format!(
                    "it needs the capability `{CHANGE}`, which none of your roles has"
                ));
            }
            _ => {}
        }
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if action.is_for_people() {
            return Some(FOR_PEOPLE.into());
        }
        if action == Action::ChangeSiteCss && !self.ai_may_publish {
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
    fn those_who_write_see_the_design_and_administrators_change_it() {
        let everything = Permissions {
            read: true,
            write: true,
            trash: true,
            types: true,
            upload: true,
            templates: true,
            css: true,
            plugins: true,
            publish: true,
        };
        for (role, _) in roles::BUILT_IN {
            let expected: &[Action] = match role {
                "administrator" => &Action::DESIGN,
                "editor" | "author" | "contributor" => &[Action::UseDesign],
                _ => &[],
            };
            assert_eq!(
                access(role, Through::Dashboard, true).allowed_with_design(),
                expected,
                "{role}"
            );
            // An AI tool never changes the tokens or deletes a font, whatever it was given.
            let given = |may: Permissions, site: bool| access(role, ai(may), site).allowed_with_design();
            let all = [
                Action::UseDesign,
                Action::WriteCss,
                Action::ChangeSiteCss,
                Action::AddFont,
            ];
            let expected: Vec<_> = all.into_iter().filter(|action| expected.contains(action)).collect();
            assert_eq!(given(everything, true), expected, "{role}");
            // CSS and fonts take a permission each. The CSS of the whole site is seen at once, so it takes publishing too.
            let without = |gone: &[Action]| {
                let left = expected.iter().filter(|action| !gone.contains(action));
                left.copied().collect::<Vec<_>>()
            };
            let [no_css, no_upload, no_publish] = [
                Permissions {
                    css: false,
                    ..everything
                },
                Permissions {
                    upload: false,
                    ..everything
                },
                Permissions {
                    publish: false,
                    ..everything
                },
            ];
            assert_eq!(given(no_css, true), without(&[Action::WriteCss, Action::ChangeSiteCss]));
            assert_eq!(given(no_upload, true), without(&[Action::AddFont]));
            assert_eq!(given(no_publish, true), without(&[Action::ChangeSiteCss]));
            assert_eq!(given(everything, false), without(&[Action::ChangeSiteCss]));
            assert_eq!(given(Permissions::default(), true), without(&all[1..]));
            assert!(access(role, ai(everything), true).check_design(Action::Edit).is_err());
        }
        let blind = Permissions {
            read: false,
            ..everything
        };
        assert!(
            access("editor", ai(blind), true)
                .check_design(Action::UseDesign)
                .is_err()
        );
    }
}
