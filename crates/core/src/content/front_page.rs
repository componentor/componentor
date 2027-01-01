//! What the front page of a site shows: the newest posts, or a page (record 0017). It's kept in one setting, like the
//! [design](super::design).
//!
//! A page is kept as its translation group, so each language shows its own version of it.

use serde_json::{Value as Json, json};

use super::Post;
use crate::changeset::ChangeSetBuilder;
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Filter, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::{Id, Result};

/// The name of the setting.
pub(crate) const FRONT_PAGE: &str = "front_page";
/// The name of the setting with the site's title.
pub const SITE_TITLE: &str = "site_title";
/// What the Event log calls a change of it.
pub const CHANGE: &str = "change_front_page";

/// What somebody chose for the front page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrontPage {
    /// Nobody has chosen, so it's the newest posts.
    #[default]
    Unchosen,
    /// The newest posts.
    Posts,
    /// The page with this translation group. Where it isn't published, visitors get the newest posts.
    Page(Id),
}

impl FrontPage {
    /// The page that was chosen, by its translation group.
    #[must_use]
    pub const fn page(self) -> Option<Id> {
        match self {
            Self::Page(group) => Some(group),
            Self::Unchosen | Self::Posts => None,
        }
    }

    fn to_json(self) -> Json {
        json!({ "page": self.page().map(|group| group.to_string()) })
    }
}

/// What the row says. Something that can't be read is as if nobody had chosen a page.
pub(crate) fn read(row: &Record) -> FrontPage {
    let page = match row.get("value") {
        Some(Scalar::Json(stored)) => stored["page"].as_str().and_then(|page| page.parse().ok()),
        _ => None,
    };
    page.map_or(FrontPage::Posts, FrontPage::Page)
}

/// What somebody chose, with its row if anybody has.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn load<S: Storage>(storage: &S) -> Result<(FrontPage, Option<Record>)> {
    let query = Query::new(Kind::Option)
        .column_eq("name", Scalar::Text(FRONT_PAGE.into()))
        .limit(1);
    let row = storage.query(&query).await?.records.pop();
    Ok((row.as_ref().map(read).unwrap_or_default(), row))
}

/// The site's title when `post` is a version of the page that was chosen, also before it's published. `None` for every other one.
pub(crate) async fn title_of_site<S: Storage>(storage: &S, post: &Post) -> Result<Option<String>> {
    let names = [FRONT_PAGE, SITE_TITLE].map(|name| Scalar::Text(name.into()));
    let query = Query::new(Kind::Option).filter(Filter::In {
        target: Target::Column("name".into()),
        values: names.into(),
    });
    let rows = storage.query(&query).await?.records;
    let named = |name: &str| {
        let is_it = |row: &&Record| row.get("name") == Some(&Scalar::Text(name.into()));
        rows.iter().find(is_it)
    };
    if named(FRONT_PAGE).and_then(|row| read(row).page()) != Some(post.translation_group) {
        return Ok(None);
    }
    let title = named(SITE_TITLE).and_then(|row| match row.get("value") {
        Some(Scalar::Json(Json::String(title))) => Some(title.clone()),
        _ => None,
    });
    Ok(Some(title.unwrap_or_default()))
}

/// Write `after` over it as it was read.
///
/// # Errors
///
/// Returns an error when the changeset can't take it.
pub(crate) fn save<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    after: FrontPage,
) -> Result<()> {
    super::design::save_setting(builder, before, (FRONT_PAGE, CHANGE), after.to_json())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{FrontPage, read};
    use crate::Id;
    use crate::record::{Kind, Record, Scalar};

    #[test]
    fn what_can_not_be_read_is_the_newest_posts() {
        let row = |value: Json| Record::new(Kind::Option, Id::from_bytes([1; 16])).with("value", Scalar::Json(value));
        for page in [FrontPage::Posts, FrontPage::Page(Id::from_bytes([2; 16]))] {
            assert_eq!(read(&row(page.to_json())), page);
        }
        for other in [
            json!(null),
            json!("x"),
            json!({ "page": "x" }),
            json!({ "template": 5 }),
        ] {
            assert_eq!(read(&row(other)), FrontPage::Posts);
        }
    }
}
