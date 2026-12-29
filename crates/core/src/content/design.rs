//! Where the [design](crate::design) of a site is kept: in one setting. So a change is one row, and whoever reads it gets
//! all of the old one or all of the new one.

use serde_json::Value as Json;

use super::front_page::{self, FrontPage};
use super::{SearchSettings, language, search};
use crate::changeset::ChangeSetBuilder;
use crate::design::Design;
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Filter, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::{LanguageTag, Result};

/// The name of the setting with the design.
pub const DESIGN: &str = "design";
/// What the Event log calls a change of it.
pub const CHANGE: &str = "change_design";

/// The design of the site, with its row if somebody has changed it.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn load<S: Storage>(storage: &S) -> Result<(Design, Option<Record>)> {
    let query = Query::new(Kind::Option)
        .column_eq("name", Scalar::Text(DESIGN.into()))
        .limit(1);
    let row = storage.query(&query).await?.records.pop();
    Ok((row.as_ref().map(read).unwrap_or_default(), row))
}

/// The main language, the design, what the front page shows and what the site says to search engines, which every page needs,
/// in one question.
///
/// # Errors
///
/// Returns an error when the site has no main language yet, or when storage fails.
pub(crate) async fn with_all<S: Storage>(storage: &S) -> Result<(LanguageTag, Design, FrontPage, SearchSettings)> {
    let names = [language::MAIN, DESIGN, front_page::FRONT_PAGE, search::SEARCH].map(|name| Scalar::Text(name.into()));
    let query = Query::new(Kind::Option).filter(Filter::In {
        target: Target::Column("name".into()),
        values: names.into(),
    });
    let rows = storage.query(&query).await?.records;
    let named = |name: &str| {
        rows.iter()
            .find(|row| row.get("name") == Some(&Scalar::Text(name.into())))
    };
    let main = language::main_in(named(language::MAIN))?;
    Ok((
        main,
        named(DESIGN).map(read).unwrap_or_default(),
        named(front_page::FRONT_PAGE).map(front_page::read).unwrap_or_default(),
        named(search::SEARCH).map(search::read).unwrap_or_default(),
    ))
}

/// Write `after` over the design as it was read.
///
/// # Errors
///
/// Returns an error when the changeset can't take it.
pub(crate) fn save<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    after: &Design,
) -> Result<()> {
    save_setting(builder, before, (DESIGN, CHANGE), after.to_json())
}

/// Write a setting that is one row, over the row as it was read. `called` is its name, and what the Event log calls the
/// change.
pub(super) fn save_setting<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    (name, change): (&str, &str),
    value: Json,
) -> Result<()> {
    let value = Scalar::Json(value);
    let id = match before {
        Some(before) => before.id,
        None => builder.new_id()?,
    };
    builder.does(id, change);
    match before {
        Some(before) => builder.update(before, before.clone().with("value", value)),
        None => {
            let row = Record::new(Kind::Option, id)
                .with("name", Scalar::Text(name.into()))
                .with("value", value)
                .with("autoload", Scalar::Bool(true))
                .with("secret", Scalar::Bool(false))
                .with("source", Scalar::Text("core".into()));
            builder.insert(row)
        }
    }
    .map(|_| ())
}

/// What the row says.
fn read(row: &Record) -> Design {
    match row.get("value") {
        Some(Scalar::Json(stored)) => Design::from_stored(stored),
        _ => Design::default(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;
    use crate::Id;

    #[test]
    fn what_a_newer_version_wrote_leaves_the_rest_as_it_is() {
        let row = |value: Json| Record::new(Kind::Option, Id::from_bytes([1; 16])).with("value", Scalar::Json(value));
        let stored = json!({
            "color": { "accent": { "light": "#7a4a1f", "dark": "#e0b184" }, "page": { "p3": "1 0 0" } },
            "motion": { "slow": "2s" }, "font": 5,
        });
        let design = read(&row(stored.clone()));
        assert_eq!(design.to_json(), stored);
        let accent = json!({ "name": "color.accent", "value": stored["color"]["accent"] });
        assert!(design.tokens()["color"].as_array().unwrap().contains(&accent));
        assert_eq!(design.page_color(), Design::default().page_color());

        // A change here leaves what can't be read, except where it says something else.
        let changed = design
            .changed(&json!({ "space": { "own": "3rem" } }))
            .unwrap()
            .to_json();
        assert_eq!(
            (&changed["motion"], &changed["color"]),
            (&stored["motion"], &stored["color"])
        );
        let page =
            json!({ "color": { "page": { "light": "#fff8ee", "dark": "#1a1612" } }, "font": { "text": "serif" } });
        let changed = design.changed(&page).unwrap().to_json();
        assert_eq!(
            (&changed["color"]["page"], &changed["font"]),
            (&page["color"]["page"], &page["font"])
        );
        let changed = design.changed(&json!({ "color": { "page": null } })).unwrap().to_json();
        assert_eq!(changed["color"], json!({ "accent": stored["color"]["accent"] }));
        assert_eq!(read(&row(json!("x"))), Design::default());
    }
}
