//! What an item can have besides its name and where it leads: what it is in a form, in words, and drawn.

use std::collections::BTreeSet;

use componentor_core::access::roles;
use componentor_core::content::icon_set::own_icon;
use componentor_core::content::menu::{Extras, ExtrasEdit, MenuItem, Opens, SeenBy, tidy_name};
use componentor_core::icons::Icon;
use componentor_core::operations::menus::MenuDetails;
use componentor_core::{Id, LanguageTag, icons};
use fluent_bundle::FluentArgs;
use serde::Serialize;

use super::super::content::value;
use super::super::icons::drawn;
use super::super::media::Shot;
use super::super::visit::Visit;
use crate::limits::Counted;
use crate::media::Copies;

type Sent = [(String, String)];

/// In front of the names inside a drawing. The pages and the script put something else there for each time that one is
/// shown, because no two on a page may have the same.
pub const DRAWN: &str = "drawn";
/// What a form has when it has these fields. A box that isn't ticked isn't sent, so this says that it was there.
const IS_THERE: &str = "more";
/// The fields with one value each, in their order. The ones of the roles and the descriptions come besides.
pub const FIELDS: [&str; 6] = ["icon", "icon_only", "picture", "opens", "new_tab", "seen_by"];

/// A role, as a box to tick.
#[derive(Debug, Clone, Serialize)]
pub struct Role {
    name: String,
    label: String,
    is_chosen: bool,
    /// Whether the site doesn't have it any more.
    is_gone: bool,
}

#[derive(Debug, Serialize)]
pub struct More {
    /// What is stored of the icon, what it's called, and the icon as SVG. All empty without one.
    icon: [String; 3],
    icon_only: bool,
    /// The same of the picture, with its address.
    picture: [String; 3],
    /// For each language: tag, name of the language, and the description. Like the picture, it does something only in a
    /// panel. Elsewhere the window doesn't ask for them, and they stay as they are.
    about: Vec<(String, String, String)>,
    is_in_panel: bool,
    /// `None` when nothing can open.
    opens: Option<&'static str>,
    new_tab: bool,
    seen_by: &'static str,
    roles: Vec<Role>,
}

/// What the site has that a choice can be of.
pub struct Known {
    /// The roles: name and label.
    roles: Vec<(String, String)>,
}

impl Known {
    pub async fn read(visit: &Visit) -> laravel::Result<Self> {
        let roles = roles::list(&Counted::new()).await?;
        Ok(Self {
            roles: roles.iter().map(|role| (role.name.clone(), visit.role(role))).collect(),
        })
    }

    /// The names that people see, of the roles that were chosen. They are in the order of the window that they are chosen
    /// in, and those that are gone come last.
    fn names(&self, seen_by: &SeenBy) -> String {
        let is_chosen = |name: &String| seen_by.roles().any(|role| role == name);
        let there = self.roles.iter().filter(|(name, _)| is_chosen(name));
        let gone = seen_by.roles().filter(|role| self.name(role).is_none());
        let names = there.map(|(_, label)| label.as_str()).chain(gone.map(String::as_str));
        names.collect::<Vec<_>>().join(", ")
    }

    /// Where a role is in that order.
    pub fn place(&self, role: &str) -> Option<usize> {
        self.roles.iter().position(|(name, _)| name == role)
    }

    /// The name that people see of a role. `None` when the site doesn't have it any more.
    pub fn name(&self, role: &str) -> Option<&str> {
        let known = self.roles.iter().find(|(name, _)| name == role);
        known.map(|(_, label)| label.as_str())
    }

    /// Who sees an item, in words. `None` for everyone.
    pub fn who(&self, visit: &Visit, seen_by: &SeenBy) -> laravel::Result<Option<String>> {
        match seen_by {
            SeenBy::Everyone => Ok(None),
            SeenBy::Roles(_) => {
                let args = FluentArgs::from_iter([("roles", self.names(seen_by))]);
                visit.text_with("menu-only-roles", &args).map(Some)
            }
            _ => visit
                .text(&format!("menu-seen-{}", word(seen_by).replace('_', "-")))
                .map(Some),
        }
    }
}

/// The answer to who sees it, as a form says it.
const fn word(seen_by: &SeenBy) -> &'static str {
    match seen_by {
        SeenBy::Everyone => "everyone",
        SeenBy::SignedIn => "signed_in",
        SeenBy::SignedOut => "signed_out",
        SeenBy::Roles(_) => "roles",
    }
}

/// What the icon of an item is called, and the icon as SVG. `None` without one. One that was deleted only says so.
pub fn icon(visit: &Visit, details: &MenuDetails, item: &MenuItem) -> laravel::Result<Option<(String, String)>> {
    let Some(icon) = item.extras.icon.as_deref() else {
        return Ok(None);
    };
    if let Some(ours) = icons::find(icon) {
        let name = ours.label(visit.language.tag()).to_owned();
        return Ok(Some((name, Icon::Ours(ours).html("", "icon"))));
    }
    let own = own_icon(icon).and_then(|id| details.icons.get(&id));
    Ok(Some(match own {
        Some(own) => (own.name.clone(), drawn(own, DRAWN)),
        None => (visit.text("menu-icon-gone")?, String::new()),
    }))
}

impl More {
    pub fn new(
        visit: &Visit,
        details: &MenuDetails,
        known: &Known,
        languages: &[(LanguageTag, String)],
        item: &MenuItem,
        may_open: bool,
        is_in_panel: bool,
    ) -> laravel::Result<Self> {
        let extras = &item.extras;
        let icon = match (&extras.icon, icon(visit, details, item)?) {
            (Some(icon), Some((name, drawn))) => [icon.clone(), name, drawn],
            _ => Default::default(),
        };
        let picture = match extras.picture {
            Some(id) => match details.pictures.get(id) {
                Some(picture) => {
                    let copies = if picture.trashed_at.is_some() {
                        Copies::InTrash(id)
                    } else {
                        Copies::Public(&picture.file)
                    };
                    let shot = Shot::small(&picture.file, copies);
                    let name = if picture.trashed_at.is_some() {
                        let args = FluentArgs::from_iter([("name", picture.name.as_str())]);
                        visit.text_with("menu-picture-in-trash", &args)?
                    } else {
                        picture.name.clone()
                    };
                    [id.to_string(), name, shot.src]
                }
                None => [id.to_string(), visit.text("menu-picture-gone")?, String::new()],
            },
            None => Default::default(),
        };
        let is_chosen = |name: &String| extras.seen_by.roles().any(|role| role == name);
        let there = known.roles.iter().map(|(name, label)| Role {
            name: name.clone(),
            label: label.clone(),
            is_chosen: is_chosen(name),
            is_gone: false,
        });
        let gone = extras.seen_by.roles().filter(|role| details.gone_roles.contains(*role));
        let gone = gone.map(|role| Role {
            name: role.clone(),
            label: role.clone(),
            is_chosen: true,
            is_gone: true,
        });
        let opens = may_open.then(|| extras.opens.as_str());
        Ok(Self {
            icon,
            icon_only: extras.icon_only,
            picture,
            about: languages
                .iter()
                .map(|(tag, language)| {
                    let own = extras.about.get(tag).cloned().unwrap_or_default();
                    (tag.to_string(), language.clone(), own)
                })
                .collect(),
            is_in_panel,
            opens,
            new_tab: extras.new_tab,
            seen_by: word(&extras.seen_by),
            roles: there.chain(gone).collect(),
        })
    }
}

/// Whether a form can say this. Whether the site has such an icon is asked when it's saved.
fn is_icon(icon: &str) -> bool {
    icons::find(icon).is_some() || own_icon(icon).is_some()
}

/// What a form says about these, or nothing when it hasn't the fields.
pub fn read(sent: &Sent) -> ExtrasEdit {
    let mut edit = ExtrasEdit {
        icon: value(sent, "icon").map(|icon| Some(icon.to_owned()).filter(|icon| is_icon(icon))),
        picture: value(sent, "picture").map(|picture| picture.parse::<Id>().ok()),
        ..ExtrasEdit::default()
    };
    if value(sent, IS_THERE).is_none() {
        return edit;
    }
    let is_ticked = |name: &str| Some(value(sent, name).is_some());
    let about = |(name, value): &(String, String)| {
        let tag = name.strip_prefix("about:")?.parse().ok()?;
        Some((tag, tidy_name(value)))
    };
    edit.about = sent.iter().filter_map(about).collect();
    edit.icon_only = is_ticked("icon_only");
    edit.new_tab = is_ticked("new_tab");
    edit.opens = value(sent, "opens").and_then(|opens| Opens::ALL.into_iter().find(|one| one.as_str() == opens));
    edit.seen_by = value(sent, "seen_by").map(|seen_by| match seen_by {
        "signed_in" => SeenBy::SignedIn,
        "signed_out" => SeenBy::SignedOut,
        "roles" => SeenBy::Roles(chosen_roles(sent)),
        _ => SeenBy::Everyone,
    });
    edit
}

fn chosen_roles(sent: &Sent) -> BTreeSet<String> {
    let role = |(name, _): &(String, String)| name.strip_prefix("role:").map(str::to_owned);
    sent.iter().filter_map(role).collect()
}

/// Whether somebody chose roles, and then none of them.
pub fn lacks_roles(sent: &Sent) -> bool {
    value(sent, "seen_by") == Some("roles") && chosen_roles(sent).is_empty()
}

/// What an item has in the field `name`, as a form sends it. A box that isn't ticked is empty.
pub fn stored(extras: &Extras, name: &str) -> String {
    let ticked = |is_so: bool| if is_so { "yes".to_owned() } else { String::new() };
    match name.split_once(':') {
        Some(("about", tag)) => {
            let own = tag.parse().ok().and_then(|tag: LanguageTag| extras.about.get(&tag));
            own.cloned().unwrap_or_default()
        }
        Some(("role", role)) => ticked(extras.seen_by.roles().any(|other| other == role)),
        _ => match name {
            "icon" => extras.icon.clone().unwrap_or_default(),
            "icon_only" => ticked(extras.icon_only),
            "picture" => extras.picture.map(|id| id.to_string()).unwrap_or_default(),
            "opens" => extras.opens.as_str().to_owned(),
            "new_tab" => ticked(extras.new_tab),
            "seen_by" => word(&extras.seen_by).to_owned(),
            _ => String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(fields: &[(&str, &str)]) -> Vec<(String, String)> {
        let pair = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        fields.iter().map(pair).collect()
    }

    #[test]
    fn a_form_says_what_is_chosen_and_what_is_not() {
        let edit = read(&sent(&[
            ("more", "yes"),
            ("icon", "cart"),
            ("picture", ""),
            ("new_tab", "yes"),
            ("seen_by", "roles"),
            ("role:editor", "yes"),
            ("about:en", " Fresh  bread "),
        ]));
        assert_eq!(
            (edit.icon.as_ref().unwrap().as_deref(), edit.picture),
            (Some("cart"), Some(None))
        );
        assert_eq!(
            (edit.icon_only, edit.new_tab, edit.opens),
            (Some(false), Some(true), None)
        );
        assert_eq!(edit.seen_by, Some(SeenBy::Roles(["editor".to_owned()].into())));
        assert_eq!(edit.about.values().next().unwrap(), "Fresh bread");
        // Other forms say nothing about it.
        assert_eq!(read(&sent(&[("name:en", "Bread")])), ExtrasEdit::default());
        assert!(lacks_roles(&sent(&[("seen_by", "roles")])));
        assert!(!lacks_roles(&sent(&[("seen_by", "everyone")])));
    }

    #[test]
    fn what_is_stored_is_what_a_form_would_send() {
        let extras = Extras {
            icon: Some("cart".into()),
            icon_only: true,
            opens: Opens::Panel,
            seen_by: SeenBy::Roles(["editor".to_owned()].into()),
            ..Extras::default()
        };
        let mut fields: Vec<_> = FIELDS.into_iter().map(str::to_owned).collect();
        fields.extend(["role:editor".to_owned(), "role:author".to_owned()]);
        let mut form = sent(&[("more", "yes")]);
        for name in fields {
            let value = stored(&extras, &name);
            if !value.is_empty() {
                form.push((name, value));
            }
        }
        let again = ExtrasEdit {
            icon: Some(extras.icon.clone()),
            icon_only: Some(true),
            new_tab: Some(false),
            opens: Some(Opens::Panel),
            seen_by: Some(extras.seen_by.clone()),
            ..ExtrasEdit::default()
        };
        assert_eq!(read(&form), again);
    }
}
