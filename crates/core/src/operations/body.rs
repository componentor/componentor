//! What a working copy says, part by part.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{Map, Value as Json, json};

use super::Version;
use crate::content::fields::CONTENT;
use crate::content::{Draft, Post};
use crate::page::{BlockId, Elements, Page, Placed, What};
use crate::record::Kind;
use crate::schema::Fields;
use crate::schema::rows::{self, Difference};
use crate::{Actor, Error, Id, Result, Timestamp};

/// Everything about an entry that people edit in its working copy.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Body {
    pub title: String,
    pub slug: String,
    pub parent: Option<Id>,
    /// The field values, without the page.
    pub fields: Map<String, Json>,
    pub page: Page,
}

/// One part of a working copy. Changes to different parts are both kept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The live entry itself: its status, and what visitors see.
    Live,
    /// The title.
    Title,
    /// The slug.
    Slug,
    /// The parent.
    Parent,
    /// The value at this place: a field such as `price`, one inside others such as `ingredients.#k3v9x2m7qa.grams`, or a whole
    /// row that came or went.
    Field(String),
    /// The order of the rows at this place.
    Order(String),
    /// This part of this element.
    Block(BlockId, What),
}

impl Part {
    /// The element that it's a part of.
    pub(super) const fn block(&self) -> Option<BlockId> {
        match self {
            Self::Block(id, _) => Some(*id),
            _ => None,
        }
    }

    /// What it is of the fields.
    fn in_fields(&self) -> Option<Difference> {
        match self {
            Self::Field(place) => Some(Difference::At(place.clone())),
            Self::Order(place) => Some(Difference::Order(place.clone())),
            _ => None,
        }
    }

    fn of_fields(what: Difference) -> Self {
        match what {
            Difference::At(place) => Self::Field(place),
            Difference::Order(place) => Self::Order(place),
        }
    }

    /// The place in the fields that it's about.
    pub(super) fn place(&self) -> Option<&str> {
        match self {
            Self::Field(place) | Self::Order(place) => Some(place),
            _ => None,
        }
    }

    /// The part as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        match self {
            Self::Live => json!({ "part": "live" }),
            Self::Title => json!({ "part": "title" }),
            Self::Slug => json!({ "part": "slug" }),
            Self::Parent => json!({ "part": "parent" }),
            Self::Field(name) => json!({ "part": "field", "field": name }),
            Self::Order(name) => json!({ "part": "order", "field": name }),
            Self::Block(id, what) => json!({ "part": "block", "block": id.as_str(), "what": what.name() }),
        }
    }
}

/// A part that two changes disagree about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    /// The part.
    pub part: Part,
    /// What it was, or is, because of someone else.
    pub theirs: Json,
    /// What the caller made of it, or wants to.
    pub yours: Json,
    /// Who the other one is, when that is known.
    pub by: Option<Actor>,
    /// When they changed it.
    pub at: Option<Timestamp>,
}

impl Clash {
    /// The clash as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = self.part.to_json();
        json["theirs"] = self.theirs.clone();
        json["yours"] = self.yours.clone();
        json["by"] = self.by.as_ref().map_or(Json::Null, actor_to_json);
        json["at"] = self.at.map_or(Json::Null, |at| at.unix_millis().into());
        json
    }
}

/// Who made a change, as JSON: the person, and the tool they used or that acted for them.
pub(super) fn actor_to_json(actor: &Actor) -> Json {
    let user = match actor.kind {
        crate::ActorKind::User => actor.id.clone(),
        _ => actor.acts_for.map(|user| user.to_string()),
    };
    json!({ "kind": actor.kind.as_str(), "user": user, "tool": actor.tool })
}

/// Someone changed the same parts since, so nothing was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overtaken {
    /// The version the entry has now.
    pub version: Version,
    /// The parts, with what both sides say.
    pub clashes: Vec<Clash>,
}

impl Overtaken {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "version": self.version.to_string(),
            "clashes": self.clashes.iter().map(Clash::to_json).collect::<Json>(),
        })
    }
}

impl fmt::Display for Overtaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.clashes.len();
        write!(f, "someone has changed this since, and nothing was done. ")?;
        if count > 0 {
            let differ = if count == 1 { "part differs" } else { "parts differ" };
            write!(f, "{count} {differ}. ")?;
        }
        write!(f, "Read version {} and try again from there", self.version)
    }
}

impl Body {
    pub fn of_post(post: &Post, elements: &Elements) -> Result<Self> {
        Self::new(&post.title, &post.slug, post.parent_id, &post.fields, elements)
    }

    /// `draft`, over what is live now. A draft holds a copy of everything, but only what someone changed in it
    /// counts. The rest may have changed since `base`, which it was made from, such as a price that is the same in
    /// every language. `None` when that is what is live now, or isn't kept: then everything in it counts.
    pub fn of_draft(draft: &Draft, base: Option<&Self>, live: &Self) -> Result<Self> {
        let mut body = Self::new(
            &draft.title,
            &draft.slug,
            draft.parent_id,
            &draft.fields,
            live.page.set(),
        )?;
        let Some(base) = base.filter(|base| *base != live) else {
            return Ok(body);
        };
        let unchanged = |part: &Part| body.is_same(base, part);
        let parts: Vec<Part> = base.simple_parts(live).into_iter().filter(unchanged).collect();
        for part in &parts {
            body.take(part, live);
        }
        if body.page == base.page {
            body.page = live.page.clone();
        }
        Ok(body)
    }

    fn new(
        title: &str,
        slug: &str,
        parent: Option<Id>,
        fields: &Map<String, Json>,
        elements: &Elements,
    ) -> Result<Self> {
        let page = match fields.get(CONTENT) {
            None => Page::empty(elements.clone()),
            Some(page) => Page::from_json(page, elements)
                .map_err(|error| Error::Invalid(format!("the content of this entry can't be read: {error}")))?,
        };
        let others = fields.iter().filter(|(name, _)| *name != CONTENT);
        let mut fields: Map<String, Json> = others.map(|(name, value)| (name.clone(), value.clone())).collect();
        let mut taken = rows::ids(&fields);
        for (name, value) in &mut fields {
            rows::with_ids(value, None, name, &mut taken);
        }
        Ok(Self {
            title: title.to_owned(),
            slug: slug.to_owned(),
            parent,
            fields,
            page,
        })
    }

    /// The field values with the page among them, as stored.
    pub fn stored_fields(&self) -> Map<String, Json> {
        let mut fields = self.fields.clone();
        if !self.page.is_empty() {
            fields.insert(CONTENT.into(), self.page.to_json());
        }
        fields
    }

    /// The pictures that it uses.
    pub fn pictures(&self, schema: &Fields) -> BTreeSet<Id> {
        let in_fields = schema.pointers(&self.fields).into_iter();
        let in_fields = in_fields
            .filter(|pointer| pointer.to == Kind::Media)
            .map(|pointer| pointer.id);
        in_fields.chain(self.page.picture_ids()).collect()
    }

    /// Take `pictures` off the page and out of the fields.
    pub fn lose_pictures(&mut self, pictures: &BTreeSet<Id>, schema: &Fields) {
        if pictures.is_empty() {
            return;
        }
        let is_lost = |placed: Placed<'_>| pictures.contains(&placed.id);
        let elements = self.page.elements();
        let lost = elements.filter(|element| element.picture().is_some_and(is_lost));
        let lost = lost.map(crate::page::Element::id).collect();
        self.page = self.page.without(&lost).without_in_css(pictures);
        self.page.lose_behind(pictures);
        schema.lose(&mut self.fields, pictures);
    }

    /// Put it in `post`.
    pub fn write_into(&self, post: &mut Post) {
        post.title.clone_from(&self.title);
        post.slug.clone_from(&self.slug);
        post.parent_id = self.parent;
        post.fields = self.stored_fields();
    }

    /// The parts besides the page that differ from `other`.
    fn simple_parts(&self, other: &Self) -> Vec<Part> {
        let parts = [Part::Title, Part::Slug, Part::Parent].into_iter();
        let fields = rows::differences(&self.fields, &other.fields).into_iter();
        parts
            .filter(|part| self.value(part) != other.value(part))
            .chain(fields.map(Part::of_fields))
            .collect()
    }

    /// What `other` changed in the row that `part` is, when all else that happened to it is that it went to another list.
    pub(super) fn in_moved_row(&self, other: &Self, part: &Part) -> Option<Vec<Part>> {
        let Part::Field(place) = part else { return None };
        let inside = rows::moved(&self.fields, &other.fields, place)?;
        Some(inside.into_iter().map(Part::of_fields).collect())
    }

    /// Whether both say the same about a part that isn't on the page. The order of rows is that of those that both have.
    pub fn is_same(&self, other: &Self, part: &Part) -> bool {
        match part.in_fields() {
            Some(what) => rows::is_same(&self.fields, &other.fields, &what),
            None => self.value(part) == other.value(part),
        }
    }

    /// Every part that differs from `other`.
    pub fn changes(&self, other: &Self) -> BTreeSet<Part> {
        let blocks = self.page.changes(&other.page).into_iter();
        let blocks = blocks.map(|(block, what)| Part::Block(block, what));
        self.simple_parts(other).into_iter().chain(blocks).collect()
    }

    /// What a part says. `null` when it isn't there.
    pub fn value(&self, part: &Part) -> Json {
        self.value_with(part, |id, what| self.page.part(id, what))
    }

    /// What its parts say, for whoever asks for many of them.
    pub fn values(&self) -> impl Fn(&Part) -> Json {
        let page = self.page.by_id();
        move |part| self.value_with(part, |id, what| page.part(id, what))
    }

    fn value_with(&self, part: &Part, on_page: impl Fn(BlockId, &What) -> Json) -> Json {
        match part {
            Part::Live => Json::Null,
            Part::Title => json!(self.title),
            Part::Slug => json!(self.slug),
            Part::Parent => self.parent.map_or(Json::Null, |id| id.to_string().into()),
            Part::Field(place) => rows::at(&self.fields, place).cloned().unwrap_or_default(),
            Part::Order(place) => rows::order(&self.fields, place),
            Part::Block(id, what) => on_page(*id, what),
        }
    }

    /// Take over a part that isn't on the page from `other`.
    fn take(&mut self, part: &Part, other: &Self) {
        match part {
            Part::Title => self.title.clone_from(&other.title),
            Part::Slug => self.slug.clone_from(&other.slug),
            Part::Parent => self.parent = other.parent,
            Part::Field(_) | Part::Order(_) => {
                if let Some(what) = part.in_fields() {
                    rows::take(&mut self.fields, &what, &other.fields);
                }
            }
            Part::Live | Part::Block(..) => {}
        }
    }

    /// This without the change that turned `before` into `after`, or the parts that have changed since.
    /// `only` some of its parts, if that is given: then check the page once all of it is done.
    pub fn revert(
        &self,
        before: &Self,
        after: &Self,
        only: Option<&BTreeSet<Part>>,
    ) -> Result<std::result::Result<Self, Vec<Part>>> {
        let wanted = |part: &Part| only.is_none_or(|only| only.contains(part));
        let mut body = self.clone();
        let mut clashes = Vec::new();
        for part in before.simple_parts(after).into_iter().filter(wanted) {
            if self.is_same(after, &part) {
                body.take(&part, before);
            } else if !self.is_same(before, &part) {
                clashes.push(part);
            }
        }
        let page = match only {
            None => self.page.revert(&before.page, &after.page)?,
            Some(only) => {
                let wanted = |id, what: &What| only.contains(&Part::Block(id, what.clone()));
                self.page.revert_only(&before.page, &after.page, &wanted)
            }
        };
        match page {
            Ok(page) => body.page = page,
            Err(blocks) => clashes.extend(blocks.into_iter().map(|(id, what)| Part::Block(id, what))),
        }
        Ok(if clashes.is_empty() { Ok(body) } else { Err(clashes) })
    }
}

/// Whether the change of a part by the caller undoes or overwrites the change of a part by someone else.
/// Different settings of one element don't.
pub(super) fn overlaps(mine: &Part, theirs: &Part) -> bool {
    match (mine, theirs) {
        // Whatever they did to an element is lost when it's removed.
        (Part::Block(one, What::Removed), Part::Block(other, _)) => one == other,
        // All of an element is theirs when it wasn't there before. That's also all that is known of one that was made and
        // written on in the same sitting: the version that the caller read may be gone, and with it what the element said.
        (Part::Block(one, _), Part::Block(other, What::Added)) => one == other,
        // A row and what is in it.
        (Part::Field(one), Part::Field(other)) => {
            one == other || rows::is_inside(one, other) || rows::is_inside(other, one)
        }
        _ => mine == theirs,
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, overlaps};
    use crate::page::What;

    /// Every pair of changes to an element, and to two of them.
    #[test]
    fn what_goes_over_what() {
        let whats = || {
            let settings = ["style", "level"].map(|name| What::Setting(name.into()));
            [What::Added, What::Removed, What::Text, What::Moved]
                .into_iter()
                .chain(settings)
        };
        let (here, there) = ("aaaaaaaaaa".parse().unwrap(), "bbbbbbbbbb".parse().unwrap());
        for mine in whats() {
            for theirs in whats() {
                let expected = mine == theirs || mine == What::Removed || theirs == What::Added;
                let [mine, other] = [here, there].map(|block| Part::Block(block, mine.clone()));
                let theirs = Part::Block(here, theirs);
                assert_eq!(overlaps(&mine, &theirs), expected, "{mine:?} over {theirs:?}");
                assert!(!overlaps(&other, &theirs), "{other:?} over {theirs:?}");
            }
        }
        let field = |name: &str| Part::Field(name.into());
        let simple = [Part::Title, Part::Slug, Part::Parent, field("price"), field("colour")];
        for (index, mine) in simple.iter().enumerate() {
            for (other, theirs) in simple.iter().enumerate() {
                assert_eq!(overlaps(mine, theirs), index == other, "{mine:?} over {theirs:?}");
            }
            assert!(!overlaps(mine, &Part::Block(here, What::Added)));
            assert!(!overlaps(&Part::Block(here, What::Removed), mine));
        }
    }
}
