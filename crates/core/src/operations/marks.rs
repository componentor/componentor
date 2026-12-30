//! What AI tools changed since a person last kept it, and keeping it or taking it back (record 0006,
//! decision 17).
//!
//! The marks aren't stored. They are worked out from the history, change by change, and from what people have
//! [kept](crate::content::Kept). So an undo, also one from the history, takes its marks with it.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::{Range, RangeInclusive};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::body::{Body, Clash, Part, actor_to_json};
use super::entry::{EntryView, Loaded, State, Version, Writing};
use super::past::Past;
use super::undo::{InTheWay, UNDO, check_effect, check_own};
use super::{Content, Host, until_written};
use crate::access::{Action, Caller};
use crate::content::{Kept, fields, kept};
use crate::page::{Arrangement, BlockId, ById, Effort, Gathered, LinkChange, Page, Text, Trace, What, turn};
use crate::ports::Storage;
use crate::schema::{Fields, Location, rows};
use crate::{Actor, ActorKind, Error, Guard, Hlc, Id, Result, RevisionInfo, Timestamp};

/// What history calls it when someone keeps changes.
pub const KEEP: &str = "keep";

/// A place in an entry that can have a mark. Everything that was done to it is kept or undone at once. As text
/// it's `title`, `field:price` or `block:k3v9x2m7qa`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// The whole entry, when an AI tool made it.
    Entry,
    /// The title.
    Title,
    /// The slug.
    Slug,
    /// The parent.
    Parent,
    /// This place in the fields, which can be a whole row.
    Field(String),
    /// The order of the rows at this place.
    Order(String),
    /// This element.
    Block(BlockId),
}

impl Place {
    fn of(part: &Part) -> Self {
        match part {
            Part::Live => Self::Entry,
            Part::Title => Self::Title,
            Part::Slug => Self::Slug,
            Part::Parent => Self::Parent,
            Part::Field(name) => Self::Field(name.clone()),
            Part::Order(name) => Self::Order(name.clone()),
            Part::Block(id, _) => Self::Block(*id),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entry => f.write_str("entry"),
            Self::Title => f.write_str("title"),
            Self::Slug => f.write_str("slug"),
            Self::Parent => f.write_str("parent"),
            Self::Field(name) => write!(f, "field:{name}"),
            Self::Order(name) => write!(f, "order:{name}"),
            Self::Block(id) => write!(f, "block:{id}"),
        }
    }
}

impl FromStr for Place {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match (text, text.split_once(':')) {
            ("entry", _) => Ok(Self::Entry),
            ("title", _) => Ok(Self::Title),
            ("slug", _) => Ok(Self::Slug),
            ("parent", _) => Ok(Self::Parent),
            (_, Some(("field", name))) if !name.is_empty() => Ok(Self::Field(name.to_owned())),
            (_, Some(("order", name))) if !name.is_empty() => Ok(Self::Order(name.to_owned())),
            (_, Some(("block", id))) => Ok(Self::Block(id.parse()?)),
            _ => Err(Error::Invalid(format!(
                "{:?} isn't a marked place. Send the `place` of a mark as you got it",
                text.chars().take(40).collect::<String>()
            ))),
        }
    }
}

/// What AI tools did in one place, and nobody has kept yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Where.
    pub place: Place,
    /// The tools, with who connected them.
    pub by: Vec<Actor>,
    /// When they last did something.
    pub at: Timestamp,
    /// The changes, by their ids in the history.
    pub changes: BTreeSet<Id>,
    /// What they did: for each part its `what`, what it `was` and what it is `now`. A text also has its
    /// `words`, with only what AI tools wrote as added. An element that is gone has the place where it was as
    /// `at`. Links that go somewhere else than they did, or are new or gone, are in `links`.
    pub did: Vec<Json>,
    /// The elements inside this one that share its mark, because they came or went with it.
    pub inside: Vec<BlockId>,
}

/// The marks on an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Marks {
    /// The version they belong to.
    pub version: Version,
    /// The marks: the fields first, then the page from top to bottom, then what is gone from it.
    pub marks: Vec<Mark>,
}

impl Marks {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mark = |mark: &Mark| {
            json!({
                "place": mark.place.to_string(),
                "by": mark.by.iter().map(actor_to_json).collect::<Json>(),
                "at": mark.at.unix_millis(),
                "changes": mark.changes.iter().map(ToString::to_string).collect::<Json>(),
                "did": mark.did,
                "inside": mark.inside.iter().map(|id| id.as_str()).collect::<Json>(),
            })
        };
        json!({
            "version": self.version.to_string(),
            "marks": self.marks.iter().map(mark).collect::<Json>(),
        })
    }
}

/// What came of taking marked changes back.
#[derive(Debug, Clone, PartialEq)]
pub struct Unmarked {
    /// The entry after it.
    pub entry: EntryView,
    /// The undo in the history, to undo in turn. `None` when there was nothing to take back.
    pub change: Option<Id>,
}

impl Unmarked {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "entry": self.entry.to_json(),
            "change": self.change.map(|change| change.to_string()),
        })
    }
}

/// What AI tools did to one part.
struct Open {
    /// The entry before the first of it.
    was: Arc<State>,
    by: Vec<Actor>,
    at: Timestamp,
    /// The clock of the last of it.
    last: Hlc,
    changes: BTreeSet<Id>,
    trace: Option<Trace>,
}

/// Where the elements that are gone were in each version that something was taken away from.
type Were = BTreeMap<usize, BTreeMap<BlockId, Json>>;

/// The marks of an entry, before they are put in a form for others.
struct Walk {
    /// The entry at the end of it.
    now: Arc<State>,
    open: BTreeMap<Part, Open>,
    returns: BTreeMap<Id, Return>,
    /// Where people had everything.
    had: Arc<State>,
    /// Whether something is marked in an element that a person took away. It shows again if they bring it back.
    hides: bool,
}

/// Elements that a change brought back.
#[derive(Default)]
struct Return {
    /// Each with the last version it was in, and also what some of them belong in and that is still gone.
    last_in: BTreeMap<Version, Vec<BlockId>>,
    /// Those that are still gone.
    missing: BTreeSet<BlockId>,
    /// Where people had them.
    had: Arrangement,
    /// Those that came inside something that is new, because a person had taken that away. Each with what it's in.
    inside_new: BTreeMap<BlockId, BlockId>,
}

const fn is_ai(info: &RevisionInfo) -> bool {
    matches!(info.actor.kind, ActorKind::McpClient)
}

/// What someone says yes to when they keep `part`. Mostly the whole place. But where an element is, is kept only when
/// that was marked: of two that change places only one has moved, and changing back can be a move of the other one.
fn kept_as(part: &Part) -> String {
    match part {
        Part::Block(id, What::Moved) => format!("place of {}", Place::Block(*id)),
        part => Place::of(part).to_string(),
    }
}

/// Say yes to `part`, up to the change `last`. Where something new is, is part of that.
fn keep_part(kept: &mut Kept, part: &Part, last: Hlc) {
    kept.keep(kept_as(part), last);
    if let Part::Block(id, What::Added) = part {
        kept.keep(kept_as(&Part::Block(*id, What::Moved)), last);
    }
}

/// The text of a part that is one.
fn text_of(body: &Body, part: &Part) -> Option<Text> {
    match (part, body.value(part)) {
        (Part::Title | Part::Slug | Part::Field(_), Json::String(text)) => Some(Text::plain(text)),
        // An element that was no text before says nothing.
        (Part::Block(id, What::Text), _) => Some(
            body.page
                .get(*id)
                .and_then(crate::page::Element::text)
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

/// How many marks are put together before others get their turn.
const MARKS_AT_ONCE: usize = 500;

impl Walk {
    /// Go through the first `end` revisions. `None` when there is nothing to mark, which is quick to see.
    async fn through<S: Storage>(past: &Past<'_, S>, kept: &Kept, end: usize, effort: &Effort) -> Result<Option<Self>> {
        let infos = &past.infos[..end];
        let new = |info: &RevisionInfo| is_ai(info) && kept.until < Some(info.hlc);
        let Some(first) = infos.iter().position(new) else {
            return Ok(None);
        };
        // What one change did can be in two revisions, so start before both.
        let first = infos[..first]
            .iter()
            .rposition(|info| info.operation_id != infos[first].operation_id)
            .map_or(0, |index| index + 1);
        let changes = past.whole_changes(first..end);
        let start = past.version_after(first);
        let mut states = past.states(start.into_iter().chain(changes.iter().map(|(_, version)| *version)));
        let mut before = match start {
            Some(version) => Some((version, states.at(version).await?)),
            None => None,
        };
        let mut open = Marked::default();
        let mut along = before.as_ref().map(|(_, state)| Along::from(state));
        for (info, version) in changes {
            let after = states.at(version).await?;
            match &before {
                Some((version, before)) => {
                    let along = along.get_or_insert_with(|| Along::from(before));
                    step(&mut open, along, kept, info, (*version, before), &after, effort).await;
                    // A history can be long, and others don't wait for all of it.
                    turn().await;
                }
                None if new(info) && !kept.has(&kept_as(&Part::Live), info.hlc) => {
                    did(&mut open, Part::Live, info, &after);
                }
                None => {}
            }
            before = Some((version, after));
        }
        let (Some(mut along), Some((_, now))) = (along.or_else(|| Some(Along::from(&before.as_ref()?.1))), before)
        else {
            return Ok(None);
        };
        let mut hides = false;
        let mut open = open.parts;
        for (id, gone) in along.gone {
            let is_marked = open.contains_key(&Part::Block(id, What::Removed));
            hides |= !is_marked && !gone.open.is_empty();
            // Undoing that it went also takes back what the tools did to it before. Not that they made it.
            open.extend(gone.open.into_iter().filter(|(part, _)| is_marked && !is_new(part)));
        }
        let (returns, had) = (along.returns, along.had.whole());
        Ok((!open.is_empty() || hides).then_some(Self {
            now,
            open,
            returns,
            had,
            hides,
        }))
    }

    /// The parts that show, by place, and the place each element shares its mark with.
    fn shown(&self) -> (BTreeMap<Place, Vec<&Part>>, BTreeMap<BlockId, BlockId>) {
        let page = &self.now.body.page;
        let is_open = |id: BlockId, what: What| self.open.contains_key(&Part::Block(id, what));
        let there: BTreeSet<BlockId> = page.elements().map(crate::page::Element::id).collect();
        let mut places: BTreeMap<Place, Vec<&Part>> = BTreeMap::new();
        let mut held = BTreeMap::new();
        let holders = page.holders();
        let made_up_for = self.made_up_for();
        let mut old: BTreeMap<*const State, BTreeMap<BlockId, BlockId>> = BTreeMap::new();
        for (part, open) in &self.open {
            if let Part::Block(id, what) = part {
                let is_there = there.contains(id);
                let shows = match what {
                    What::Removed => !is_there,
                    What::Added => is_there,
                    _ => is_there && !is_open(*id, What::Added) && !made_up_for.contains(part),
                };
                if !shows {
                    continue;
                }
                let holder = match what {
                    What::Added => holders.get(id).filter(|holder| is_open(**holder, What::Added)),
                    What::Removed => old
                        .entry(Arc::as_ptr(&open.was))
                        .or_insert_with(|| open.was.body.page.holders())
                        .get(id)
                        .filter(|holder| !there.contains(holder) && is_open(**holder, What::Removed)),
                    _ => None,
                };
                if let Some(holder) = holder {
                    held.insert(*id, *holder);
                    continue;
                }
            } else if self.is_in_a_marked_row(part) || self.is_in_a_row_that_is_gone(part) {
                continue;
            }
            places.entry(Place::of(part)).or_default().push(part);
        }
        for (new, id) in self.inside_new() {
            if !is_open(id, What::Added) {
                held.insert(id, new);
            }
        }
        // The outermost one has the mark.
        let top = |mut id: BlockId| {
            while let Some(holder) = held.get(&id) {
                id = *holder;
            }
            id
        };
        let inside = held.keys().map(|id| (*id, top(*id))).collect();
        (places, inside)
    }

    /// Whether a row around `part` has a mark, which is about everything in it.
    fn is_in_a_marked_row(&self, part: &Part) -> bool {
        let mut place = part.place().unwrap_or_default();
        while let Some((around, _)) = place.rsplit_once('.') {
            place = around;
            if self.open.contains_key(&Part::Field(place.to_owned())) {
                return true;
            }
        }
        false
    }

    /// Whether `part` was in a row that isn't there. It's marked again when the row comes back.
    fn is_in_a_row_that_is_gone(&self, part: &Part) -> bool {
        let row = part.place().and_then(|place| {
            let at = place.rfind('#')?;
            let end = place[at..].find('.')?;
            Some(&place[..at + end])
        });
        row.is_some_and(|row| rows::at(&self.now.body.fields, row).is_none())
    }

    /// What a tool put on the page again inside something new, with that. It shares the mark, because it goes with it.
    fn inside_new(&self) -> Vec<(BlockId, BlockId)> {
        let holders = self.now.body.page.holders();
        let mut found = Vec::new();
        for (part, open) in &self.open {
            let Part::Block(new, What::Added) = part else { continue };
            let returns = open.changes.iter().filter_map(|change| self.returns.get(change));
            for (id, _) in returns
                .flat_map(|back| &back.inside_new)
                .filter(|(_, holder)| *holder == new)
            {
                let mut around = std::iter::successors(holders.get(id), |id| holders.get(id));
                if around.any(|holder| holder == new) {
                    found.push((*new, *id));
                }
            }
        }
        found
    }

    async fn marks(&self, schema: &Fields, effort: &Effort) -> Vec<Mark> {
        let (places, inside) = self.shown();
        let order: BTreeMap<BlockId, usize> = self.now.body.page.elements().map(|one| one.id()).zip(0..).collect();
        let gone = self.with_what_is_gone();
        let (gone, there) = (gone.by_id(), self.now.body.page.by_id());
        let mut were = Were::new();
        let mut together: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for (id, top) in &inside {
            together.entry(*top).or_default().push(*id);
        }
        let mut marks: Vec<Mark> = Vec::new();
        for (place, parts) in places {
            // There can be tens of thousands of them, and others don't wait for all.
            if marks.len().is_multiple_of(MARKS_AT_ONCE) {
                turn().await;
            }
            let inside: Vec<BlockId> = match &place {
                Place::Block(id) => together.remove(id).unwrap_or_default(),
                _ => Vec::new(),
            };
            let own = parts.iter().filter_map(|part| self.open.get(*part));
            // Everything in the elements that share the mark, and what was done to a new element later.
            let ids: BTreeSet<BlockId> = match &place {
                Place::Block(id) => inside.iter().copied().chain([*id]).collect(),
                _ => BTreeSet::new(),
            };
            let more = ids.iter().flat_map(|id| self.open.range(all_of(*id)));
            let all: Vec<&Open> = own.chain(more.map(|(_, open)| open)).collect();
            let mut by: Vec<Actor> = Vec::new();
            for actor in all.iter().flat_map(|open| &open.by) {
                if !by.contains(actor) {
                    by.push(actor.clone());
                }
            }
            marks.push(Mark {
                by,
                at: all
                    .iter()
                    .map(|open| open.at)
                    .max()
                    .unwrap_or(Timestamp::from_unix_millis(0)),
                changes: all.iter().flat_map(|open| open.changes.iter().copied()).collect(),
                did: parts
                    .into_iter()
                    .map(|part| self.did(part, schema, (&gone, &there), &mut were, effort))
                    .collect(),
                inside,
                place,
            });
        }
        marks.sort_by_key(|mark| match &mark.place {
            Place::Block(id) => (1, order.get(id).copied().unwrap_or(usize::MAX)),
            _ => (0, 0),
        });
        marks
    }

    /// The page with everything the tools took away, as it was before they came. Each text in it is one that was there.
    fn with_what_is_gone(&self) -> Page {
        let page = &self.now.body.page;
        let gone: BTreeMap<BlockId, &Open> = self
            .open
            .iter()
            .filter_map(|(part, open)| match part {
                Part::Block(id, What::Removed) => Some((*id, open)),
                _ => None,
            })
            .collect();
        if gone.is_empty() {
            return page.clone();
        }
        let ids: Vec<_> = gone.iter().map(|(id, open)| (*id, &open.was.body.page)).collect();
        let mut parts = Vec::new();
        for (part, open) in &self.open {
            match (part, &open.trace) {
                (Part::Block(id, _), _) if !gone.contains_key(id) => {}
                // Others wrote in it after a tool did, and what it was without that tool never was. So it's as it was
                // when it was taken away.
                (Part::Block(_, What::Text), Some(trace)) if trace.is_shared() => {}
                (Part::Block(id, what), _) => parts.push((*id, what, &open.was.body.page)),
                _ => {}
            }
        }
        page.with_from(&ids, &Arrangement::default()).0.with_parts(&parts)
    }

    /// What was done to one part, as JSON. `gone` has the page with what was taken away, `there` the one that is there
    /// now, and `places` where what was taken away was.
    fn did(
        &self,
        part: &Part,
        schema: &Fields,
        (gone, there): (&ById<'_>, &ById<'_>),
        places: &mut Were,
        effort: &Effort,
    ) -> Json {
        let open = &self.open[part];
        let (was, now) = (&open.was.body, &self.now.body);
        let what = match part {
            Part::Live => return json!({ "what": "added" }),
            Part::Block(_, what) => what.name(),
            _ => "value".into(),
        };
        let mut json = json!({ "what": what });
        match part {
            Part::Block(_, What::Moved) => return json,
            Part::Block(id, What::Added) => {
                let all = there.get(*id).map(|one| links_in(one, effort)).unwrap_or_default();
                put_links(&mut json, &all);
                return json;
            }
            Part::Block(id, What::Removed) => {
                json["was"] = gone.get(*id).map_or(Json::Null, crate::page::Element::to_json);
                json["at"] = places
                    .entry(Arc::as_ptr(&open.was).addr())
                    .or_insert_with(|| was.page.places_on(&now.page, effort))
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| json!({ "end_of": null }));
                return json;
            }
            Part::Field(name) | Part::Order(name) => {
                let sent = |body: &Body| fields::sent(schema, name, body.value(part));
                let (Some(was), Some(now)) = (sent(was), sent(now)) else {
                    json["withheld"] = true.into();
                    return json;
                };
                (json["was"], json["now"]) = (was, now);
            }
            _ => (json["was"], json["now"]) = (was.value(part), now.value(part)),
        }
        if let Some(trace) = &open.trace {
            json["words"] = trace.words().iter().map(crate::page::Word::to_json).collect();
            put_links(&mut json, &trace.links());
        } else if let (Part::Field(_), Some(link)) = (part, link_field(&json["was"], &json["now"])) {
            put_links(&mut json, &[link]);
        }
        json
    }

    /// The places that must be undone before `places` can be: what the tools moved into an element that goes, and
    /// what held an element before they moved it out and took that away.
    fn with_what_they_need(&self, places: &[Place]) -> Vec<Place> {
        let mut inside: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for (id, holder) in self.now.body.page.holders() {
            inside.entry(holder).or_default().push(id);
        }
        // What held each element then. Many of them were often moved in one change.
        let mut held = BTreeMap::new();
        let is_open = |id: BlockId, what: What| self.open.contains_key(&Part::Block(id, what));
        let mut all = places.to_vec();
        let mut known: BTreeSet<Place> = places.iter().cloned().collect();
        let mut next = 0;
        while let Some(place) = all.get(next).cloned() {
            next += 1;
            let Place::Block(id) = place else { continue };
            let mut needs = Vec::new();
            if is_open(id, What::Added) {
                let mine = inside.get(&id).into_iter().flatten().copied();
                needs.extend(mine.filter(|id| is_open(*id, What::Moved) || is_open(*id, What::Added)));
            }
            if let Some(open) = self.open.get(&Part::Block(id, What::Moved)) {
                let was = held
                    .entry(Arc::as_ptr(&open.was))
                    .or_insert_with(|| open.was.body.page.holders());
                needs.extend(was.get(&id).filter(|holder| is_open(**holder, What::Removed)));
            }
            for id in needs {
                if known.insert(Place::Block(id)) {
                    all.push(Place::Block(id));
                }
            }
        }
        all
    }

    /// The moves that others, or the tools themselves, have made up for.
    fn made_up_for(&self) -> BTreeSet<&Part> {
        let is_new = |id| self.open.contains_key(&Part::Block(id, What::Added));
        let mut back = Back::of(&self.now.body);
        let moves = self.open.iter().filter(|(part, open)| back.has(part, open));
        moves
            .map(|(part, _)| part)
            .filter(|part| part.block().is_some_and(|id| !is_new(id)))
            .collect()
    }

    /// What `parts` say now and said before the tools came, for someone who has to choose.
    fn clashes<'a>(&self, parts: impl Iterator<Item = &'a Part>) -> Vec<Clash> {
        let now = self.now.body.values();
        // Many of them often start from one version.
        let mut were = BTreeMap::new();
        let clash = |part: &Part| {
            let open = &self.open[part];
            let was = were
                .entry(Arc::as_ptr(&open.was))
                .or_insert_with(|| open.was.body.values());
            Clash {
                theirs: now(part),
                yours: was(part),
                by: open.by.last().cloned(),
                at: Some(open.at),
                part: part.clone(),
            }
        };
        parts.map(clash).collect()
    }

    /// Everything open in `places`, or all that shows. All moves together also have those that only show in where
    /// the others are.
    fn parts_of(&self, places: Option<&[Place]>) -> BTreeSet<Part> {
        let (shown, inside) = self.shown();
        let mut parts = BTreeSet::new();
        let there = self.now.body.page.by_id();
        let places: Option<BTreeSet<&Place>> = places.map(|places| places.iter().collect());
        if places.is_none() {
            let moved = |part: &&Part| matches!(part, Part::Block(id, What::Moved) if there.get(*id).is_some());
            parts.extend(self.open.keys().filter(moved).cloned());
        }
        let is_asked =
            |place: &Place| shown.contains_key(place) && places.as_ref().is_none_or(|places| places.contains(place));
        let is_in = |part: &&Part| match part {
            Part::Block(id, _) => {
                is_asked(&Place::Block(*id)) || inside.get(id).is_some_and(|top| is_asked(&Place::Block(*top)))
            }
            // What a tool did in a row that it also added goes with that.
            part => {
                let mut place = part.place().unwrap_or_default();
                let mut around = std::iter::from_fn(|| {
                    place = place.rsplit_once('.')?.0;
                    Some(Place::Field(place.to_owned()))
                });
                is_asked(&Place::of(part)) || around.any(|place| is_asked(&place))
            }
        };
        parts.extend(self.open.keys().filter(is_in).cloned());
        parts
    }
}

/// Each of `places` once, because nobody checks how often a caller says the same.
fn once(places: &[Place]) -> Vec<Place> {
    places.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect()
}

/// The links in an element that is new, and in what is inside it.
fn links_in(element: &crate::page::Element, effort: &Effort) -> Vec<LinkChange> {
    let mut found = Vec::new();
    let mut waiting = vec![element];
    while let Some(next) = waiting.pop() {
        if let Some(text) = next.text() {
            found.extend(Trace::links_between(&Text::default(), &text, effort));
        }
        let inside: Vec<_> = next.children().collect();
        waiting.extend(inside.into_iter().rev());
    }
    found
}

/// The change of a field that holds a link, when it goes somewhere else.
fn link_field(was: &Json, now: &Json) -> Option<LinkChange> {
    let part = |side: &Json, name: &str| side.get(name).and_then(Json::as_str).map(str::to_owned);
    let (before, after) = (part(was, "url"), part(now, "url"));
    let text = part(now, "text").or_else(|| part(was, "text")).unwrap_or_default();
    (before != after).then_some(LinkChange {
        text,
        was: before,
        now: after,
    })
}

fn put_links(json: &mut Json, links: &[LinkChange]) {
    if !links.is_empty() {
        json["links"] = links.iter().map(LinkChange::to_json).collect();
    }
}

/// An element that isn't on the page, as it last was.
struct Gone {
    /// The last version it was in.
    version: Version,
    was: Arc<State>,
    /// What the tools had done to it.
    open: Vec<(Part, Open)>,
}

/// Everything about the element `id`.
const fn all_of(id: BlockId) -> RangeInclusive<Part> {
    Part::Block(id, What::Added)..=Part::Block(id, What::Moved)
}

/// What AI tools did, while the changes are gone through. A page that is replaced over and over has far more of it than one
/// change has to do with, so nothing here looks at all of it.
#[derive(Default)]
struct Marked {
    parts: BTreeMap<Part, Open>,
    /// The elements that were moved.
    moved: BTreeSet<BlockId>,
}

impl Marked {
    fn remove(&mut self, part: &Part) -> Option<Open> {
        if let Part::Block(id, What::Moved) = part {
            self.moved.remove(id);
        }
        self.parts.remove(part)
    }

    /// Take out everything about an element.
    fn take(&mut self, id: BlockId) -> Vec<(Part, Open)> {
        self.moved.remove(&id);
        self.parts.extract_if(all_of(id), |_, _| true).collect()
    }

    fn put(&mut self, all: Vec<(Part, Open)>) {
        for (part, open) in all {
            if let Part::Block(id, What::Moved) = part {
                self.moved.insert(id);
            }
            self.parts.insert(part, open);
        }
    }
}

/// The entry with every element where people had it.
struct Had {
    /// The entry without its page.
    around: Arc<State>,
    page: Gathered,
    /// All of it, if somebody has asked since it last changed.
    whole: Option<Arc<State>>,
}

impl Had {
    fn from(start: &Arc<State>) -> Self {
        Self {
            around: start.with_page(Page::default()),
            page: Gathered::of(&start.body.page),
            whole: Some(Arc::clone(start)),
        }
    }

    /// As an entry. That is as much work as everything that was ever on it, so only ask when it matters.
    fn whole(&mut self) -> Arc<State> {
        let whole = self
            .whole
            .take()
            .unwrap_or_else(|| self.around.with_page(self.page.page()));
        self.whole = Some(Arc::clone(&whole));
        whole
    }
}

/// What going through the changes one by one remembers besides the marks.
struct Along {
    /// Where others have worked, so that a new entry isn't only an AI tool's any more.
    others: BTreeSet<Place>,
    /// The elements that others have worked on since a tool made them.
    shared: BTreeSet<BlockId>,
    /// The entry with every element where people had it, also what is gone. Which of two that changed places has
    /// moved can only be said for all moves together, and two that are both gone say nothing of which was first. What
    /// is new by a tool isn't in it: nothing has moved because that did.
    had: Had,
    /// What went, whoever took it away. The ids of elements are no secret and can be used again, so what comes back
    /// under one is compared with what went.
    gone: BTreeMap<BlockId, Gone>,
    /// Those of them that are in `had`.
    lost: BTreeSet<BlockId>,
    returns: BTreeMap<Id, Return>,
}

impl State {
    /// The same entry with another page, for comparing.
    fn with_page(&self, page: Page) -> Arc<Self> {
        let mut body = self.body.clone();
        body.page = page;
        Arc::new(Self {
            post: Arc::clone(&self.post),
            body,
        })
    }
}

impl Along {
    fn from(start: &Arc<State>) -> Self {
        Self {
            others: BTreeSet::new(),
            shared: BTreeSet::new(),
            had: Had::from(start),
            gone: BTreeMap::new(),
            lost: BTreeSet::new(),
            returns: BTreeMap::new(),
        }
    }

    /// When this change brings elements back: the entry before it, but with them as they last were. Then whatever is
    /// different about them now is a change like any other, by whoever brought them back.
    ///
    /// Something that a person took away is new when a tool puts it there again.
    fn bring_back(
        &mut self,
        open: &mut Marked,
        info: &RevisionInfo,
        marks: impl Fn(&Part) -> bool,
        before: &Arc<State>,
        after: &State,
    ) -> Option<Arc<State>> {
        if self.gone.is_empty() {
            return None;
        }
        let (was, is) = (ids_of(before), ids_of(after));
        let back = is.difference(&was).copied().filter(|id| {
            let is_missed =
                open.parts.contains_key(&Part::Block(*id, What::Removed)) || !marks(&Part::Block(*id, What::Added));
            self.gone.contains_key(id) && is_missed
        });
        let back: Vec<BlockId> = back.collect();
        if back.is_empty() {
            return None;
        }
        let arrangement = self.had.page.arrangement();
        // What they belong in can still be gone.
        let mut missing = BTreeSet::new();
        let holders = arrangement.holders();
        for id in &back {
            let mut next = holders.get(id).copied();
            while let Some(id) = next.filter(|id| !was.contains(id) && !back.contains(id) && self.gone.contains_key(id))
            {
                missing.insert(id);
                next = holders.get(&id).copied();
            }
        }
        let sources = back.iter().chain(&missing);
        let sources: Vec<_> = sources.map(|id| (*id, &self.gone[id].was.body.page)).collect();
        let (page, along) = before.body.page.with_from(&sources, &arrangement);
        let mut last_in: BTreeMap<Version, Vec<BlockId>> = BTreeMap::new();
        for id in &missing {
            last_in.entry(self.gone[id].version).or_default().push(*id);
        }
        for id in back {
            open.remove(&Part::Block(id, What::Removed));
            if let Some(gone) = self.gone.remove(&id) {
                self.lost.remove(&id);
                last_in.entry(gone.version).or_default().push(id);
                open.put(gone.open);
            }
        }
        missing.extend(along);
        let had = arrangement;
        let inside_new = BTreeMap::new();
        self.returns.insert(
            info.operation_id,
            Return {
                last_in,
                missing,
                had,
                inside_new,
            },
        );
        Some(before.with_page(page))
    }
}

/// The elements on the page.
fn ids_of(state: &State) -> BTreeSet<BlockId> {
    state.body.page.elements().map(crate::page::Element::id).collect()
}

/// Remember that an AI tool did something to `part`.
fn did<'a>(open: &'a mut Marked, part: Part, info: &RevisionInfo, was: &Arc<State>) -> &'a mut Open {
    if let Part::Block(id, What::Moved) = part {
        open.moved.insert(id);
    }
    let it = open.parts.entry(part).or_insert_with(|| Open {
        was: Arc::clone(was),
        by: Vec::new(),
        at: info.created_at,
        last: info.hlc,
        changes: BTreeSet::new(),
        trace: None,
    });
    it.by.retain(|actor| *actor != info.actor);
    it.by.push(info.actor.clone());
    (it.at, it.last) = (info.created_at, info.hlc);
    it.changes.insert(info.operation_id);
    it
}

/// Take in one change.
async fn step(
    open: &mut Marked,
    along: &mut Along,
    kept: &Kept,
    info: &RevisionInfo,
    (version, really_before): (Version, &Arc<State>),
    after: &State,
    effort: &Effort,
) {
    let marks = |part: &Part| is_ai(info) && !kept.has(&kept_as(part), info.hlc);
    let with_returned = along.bring_back(open, info, marks, really_before, after);
    let before = with_returned.as_ref().unwrap_or(really_before);
    let mut changed = before.body.changes(&after.body);
    let is_move = |part: &Part| matches!(part, Part::Block(_, What::Moved));
    if let Some(Return {
        missing,
        last_in,
        inside_new,
        ..
    }) = along.returns.get_mut(&info.operation_id)
    {
        changed.retain(|part| !matches!(part, Part::Block(id, What::Removed) if missing.contains(id)));
        // When one that came back is on another side of one that stayed, it isn't the other one that moved.
        changed.retain(|part| !is_move(part));
        changed.extend(really_before.body.changes(&after.body).into_iter().filter(is_move));
        let back = last_in.values().flatten().filter(|id| !missing.contains(id));
        // It's where people had it when that is so next to what hasn't moved. Next to something that has, it isn't.
        let known = open.moved.iter().copied();
        let had = along.had.whole().body.page.without(
            &known
                .filter(|id| !last_in.values().flatten().any(|one| one == id))
                .collect(),
        );
        let page = &after.body.page;
        let (had_places, by_had) = (had.arrangement(), page.in_place(&had));
        let by_before = page.in_place(&before.body.page);
        let moved = back.filter(|id| {
            let in_place = if had_places.has(**id) { &by_had } else { &by_before };
            !in_place.contains(id)
        });
        changed.extend(moved.map(|id| Part::Block(*id, What::Moved)));
        // What a person took away is new when a tool puts it there again, also around something that isn't.
        let page = &after.body.page;
        let new: BTreeSet<BlockId> = missing.iter().copied().filter(|id| page.get(*id).is_some()).collect();
        changed.retain(|part| part.block().is_none_or(|id| !new.contains(&id)));
        changed.extend(new.iter().map(|id| Part::Block(*id, What::Added)));
        let holders = page.holders();
        for id in last_in.values().flatten().filter(|id| !missing.contains(id)) {
            let around = std::iter::successors(holders.get(id), |id| holders.get(id));
            if let Some(holder) = around.copied().find(|holder| new.contains(holder)) {
                inside_new.insert(*id, holder);
            }
        }
    }
    // What others put somewhere is there from now on, also for what the tools have moved.
    let mut placed = BTreeSet::new();
    let mut theirs = BTreeSet::new();
    let holders_now = LazyCell::new(|| after.body.page.holders());
    let holders_before = LazyCell::new(|| before.body.page.holders());
    for part in &changed {
        effort.rest().await;
        let place = Place::of(part);
        let marks = marks(part);
        if !marks {
            along.others.insert(place.clone());
            along.shared.extend(part.block());
            // Whoever makes it a heading of another level has chosen a heading.
            if let Some(style) = style_chosen_with(part, &open.parts, &after.body) {
                open.remove(&style);
            }
        }
        let is_theirs = marks && open.parts.contains_key(&Part::Live) && !along.others.contains(&place);
        match part {
            Part::Block(id, What::Removed) => {
                let its = open.take(*id);
                let was_new = its.iter().any(|(part, _)| is_new(part));
                // What only tools worked on came and went again.
                if is_theirs || (marks && was_new && !along.shared.contains(id)) {
                    if is_theirs {
                        did(open, Part::Live, info, before);
                    }
                    continue;
                }
                let gone = Gone {
                    version,
                    was: Arc::clone(really_before),
                    open: its,
                };
                along.gone.insert(*id, gone);
                if along.had.page.has(*id) {
                    along.lost.insert(*id);
                }
            }
            Part::Block(id, What::Added) => {
                if marks {
                    along.shared.remove(id);
                }
                if marks && !is_theirs {
                    theirs.insert(*id);
                } else {
                    placed.insert(*id);
                }
            }
            // Someone put it on another side of its neighbour, or the neighbour on another side of it. That a tool had
            // put it in here is not what they did.
            Part::Block(id, What::Moved)
                if !marks && open.parts.contains_key(part) && {
                    let now = holders_now.get(id);
                    now == holders_before.get(id) && now.copied() != along.had.page.holder(*id)
                } => {}
            Part::Block(id, What::Moved) if !marks || is_theirs => {
                open.remove(part);
                placed.insert(*id);
            }
            _ => {
                // A text can hold words of both. Anything else is whatever the last one made it.
                match open.parts.get_mut(part).map(|open| open.trace.as_mut()) {
                    Some(Some(trace)) => trace.change(&text_of(&after.body, part).unwrap_or_default(), marks, effort),
                    Some(None) if !marks => drop(open.remove(part)),
                    _ => {}
                }
            }
        }
        if !marks {
            continue;
        }
        if is_theirs {
            did(open, Part::Live, info, before);
            continue;
        }
        let is_known = open.parts.contains_key(part);
        let had;
        let was = match part {
            Part::Block(_, What::Moved) if !is_known => {
                had = along.had.whole();
                &had
            }
            Part::Block(_, What::Added) => really_before,
            _ => before,
        };
        let it = did(open, part.clone(), info, was);
        if !is_known && let (Some(was), Some(now)) = (text_of(&was.body, part), text_of(&after.body, part)) {
            let mut trace = Trace::new(&was);
            trace.change(&now, true, effort);
            it.trace = Some(trace);
        }
    }
    // What was marked in a row that has come back can say something else by now.
    for row in changed.iter().filter_map(Part::place) {
        let is_back = rows::at(&after.body.fields, row).is_some();
        let mut same = Vec::new();
        for (part, open) in &mut open.parts {
            if !is_back || !part.place().is_some_and(|place| rows::is_inside(place, row)) {
                continue;
            }
            match &mut open.trace {
                Some(trace) => {
                    trace.change(&text_of(&after.body, part).unwrap_or_default(), is_ai(info), effort);
                    if trace.is_clean() {
                        same.push(part.clone());
                    }
                }
                None if after.body.is_same(&open.was.body, part) => same.push(part.clone()),
                None => {}
            }
        }
        for part in same {
            open.remove(&part);
        }
    }
    // With a type that is back, so are the settings it doesn't have, whoever chose them for the other one.
    let back: Vec<Part> = changed
        .iter()
        .filter(|part| is_type_back(part, &open.parts, &after.body))
        .cloned()
        .collect();
    for part in back {
        let Some(id) = part.block() else { continue };
        let was = Arc::clone(&open.parts[&part].was);
        let is_back = |part: &Part, _: &mut Open| {
            matches!(part, Part::Block(_, What::Setting(_)))
                && after.body.value(part) == was.body.value(part)
                && after.body.value(part).is_null()
        };
        open.parts.extract_if(all_of(id), is_back).for_each(drop);
    }
    // What says the same as without the tools needs no mark. Only what this changed can do so since the last one.
    for part in &changed {
        let says_the_same = match (part, open.parts.get(part)) {
            (Part::Live | Part::Block(_, What::Added | What::Removed | What::Moved), _) | (_, None) => false,
            (part, Some(open)) => match &open.trace {
                Some(trace) => trace.is_clean(),
                None => after.body.is_same(&open.was.body, part),
            },
        };
        if says_the_same {
            open.remove(part);
        }
    }
    theirs.retain(|id| along.had.page.has(*id));
    if !placed.is_empty() || !theirs.is_empty() {
        let came = along.had.page.take_from(&after.body.page, &placed);
        along.had.page.remove(&theirs);
        along.had.whole = None;
        for id in came.iter().chain(&theirs) {
            if along.gone.contains_key(id) && along.had.page.has(*id) {
                along.lost.insert(*id);
            } else {
                along.lost.remove(id);
            }
        }
        if !open.moved.is_empty() {
            let had = along.had.whole();
            for id in &open.moved {
                if let Some(open) = open.parts.get_mut(&Part::Block(*id, What::Moved)) {
                    open.was = Arc::clone(&had);
                }
            }
        }
    }
    // Without what stood next to it, an element isn't back yet, whoever took that away: it can come back too.
    if !along.lost.is_empty() {
        return;
    }
    let is_old = |id: &&BlockId| !open.parts.contains_key(&Part::Block(**id, What::Added));
    let old: Vec<Part> = open
        .moved
        .iter()
        .filter(is_old)
        .map(|id| Part::Block(*id, What::Moved))
        .collect();
    let mut back = Back::of(&after.body);
    if old.iter().all(|part| back.has(part, &open.parts[part])) {
        for part in &old {
            open.remove(part);
        }
    }
}

/// Whether a part says that an element is new.
const fn is_new(part: &Part) -> bool {
    matches!(part, Part::Block(_, What::Added))
}

/// The type of an element that the tools gave it, when `part` is a setting that it has only with that type.
fn style_chosen_with(part: &Part, open: &BTreeMap<Part, Open>, now: &Body) -> Option<Part> {
    let Part::Block(id, What::Setting(_)) = part else {
        return None;
    };
    let style = Part::Block(*id, What::Setting("style".into()));
    let was = &open.get(&style)?.was.body;
    (style != *part && was.value(part).is_null() && !now.value(part).is_null()).then_some(style)
}

/// Whether an element has the type again that it had before the tools gave it another.
fn is_type_back(part: &Part, open: &BTreeMap<Part, Open>, now: &Body) -> bool {
    let is_style = matches!(part, Part::Block(_, What::Setting(name)) if name == "style");
    is_style
        && open
            .get(part)
            .is_some_and(|open| open.was.body.value(part) == now.value(part))
}

/// Whether elements that were moved are where they were. Many moves often start from one version.
struct Back<'a> {
    now: &'a Body,
    in_place: BTreeMap<*const State, BTreeSet<BlockId>>,
}

impl<'a> Back<'a> {
    const fn of(now: &'a Body) -> Self {
        let in_place = BTreeMap::new();
        Self { now, in_place }
    }

    fn has(&mut self, part: &Part, open: &Open) -> bool {
        let Part::Block(id, What::Moved) = part else {
            return false;
        };
        let in_place = self
            .in_place
            .entry(Arc::as_ptr(&open.was))
            .or_insert_with(|| self.now.page.in_place(&open.was.body.page));
        in_place.contains(id)
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// What AI tools changed in the entry since a person last kept it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see the working copy.
    pub async fn marks(&self, caller: &Caller, id: Id) -> Result<Marks> {
        until_written!(async {
            let (_, loaded) = self.load_for(caller, id, Action::History).await?;
            let past = Past::load(self.storage, &self.elements, id).await?;
            let (kept, _) = kept::load(self.storage, id).await?;
            let walk = Walk::through(&past, &kept, past.infos.len(), &self.effort).await?;
            self.marks_of(&loaded, &past, walk, &self.effort).await
        })
    }

    /// What a walk through all of the history found.
    async fn marks_of(
        &self,
        loaded: &Loaded,
        past: &Past<'_, S>,
        walk: Option<Walk>,
        effort: &Effort,
    ) -> Result<Marks> {
        // The history is read after the entry, so it can be ahead.
        let version = past.version_after(past.infos.len()).unwrap_or(loaded.version);
        let marks = match walk {
            None => Vec::new(),
            Some(walk) => {
                let location = Location::PostType(loaded.state.post.post_type.clone());
                walk.marks(&fields::of(self.storage, &location).await?, effort).await
            }
        };
        Ok(Marks { version, marks })
    }

    /// Keep what AI tools did in `places`, or everywhere. `seen` is the version the caller looked at: what the tools
    /// did after that stays marked.
    ///
    /// Only people keep. A tool that could would hide what it does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not edit the entry or is an AI tool, and [`Error::Invalid`]
    /// when there is no such version.
    pub async fn keep(&self, caller: &Caller, id: Id, seen: Version, places: Option<&[Place]>) -> Result<Marks> {
        until_written!(self.try_keep(caller, id, seen, places))
    }

    async fn try_keep(&self, caller: &Caller, id: Id, seen: Version, places: Option<&[Place]>) -> Result<Marks> {
        let (access, loaded) = self.load_for(caller, id, Action::Edit).await?;
        if access.is_ai() {
            let why = "only a person can keep what an AI tool changed".to_owned();
            return Err(access.refuse(Action::Edit, &loaded.subject(), why));
        }
        let past = Past::load(self.storage, &self.elements, id).await?;
        let (before, record) = kept::load(self.storage, id).await?;
        let end = past.position(seen)?;
        let last = past.infos[..end].last().map(|info| info.hlc).ok_or(Error::NotFound)?;
        let mut kept = before.clone();
        // What is left is read with as much work as any other request has for it, so that it says the same as the next one.
        let mut effort = Effort::default();
        let mut left = None;
        if let Some(walk) = Walk::through(&past, &before, end, &self.effort).await? {
            match places {
                Some(places) if !places.contains(&Place::Entry) => {
                    for part in walk.parts_of(Some(places)) {
                        keep_part(&mut kept, &part, last);
                    }
                }
                _ => kept.keep_all(last),
            }
            // When that was the last of them, everything is kept, which is shorter.
            left = Walk::through(&past, &kept, end, &effort).await?;
            if left
                .as_ref()
                .is_none_or(|walk| !walk.hides && walk.shown().0.is_empty())
            {
                left = None;
                kept.keep_all(last);
            }
        }
        if kept != before {
            let mut builder = self.builder(access.actor(), &[&loaded])?;
            builder.does(id, KEEP);
            builder.require(Guard::unchanged(&loaded.post_record))?;
            kept::put(&mut builder, record.as_ref(), &kept)?;
            self.storage.apply(&builder.build()).await?;
        }
        let left = match left.filter(|_| end == past.infos.len()) {
            Some(walk) => Some(walk),
            None => {
                effort = Effort::default();
                Walk::through(&past, &kept, past.infos.len(), &effort).await?
            }
        };
        self.marks_of(&loaded, &past, left, &effort).await
    }

    /// Take back what AI tools did in `places`, or everywhere it's marked. `seen` is the version the caller looked
    /// at. What people did elsewhere stays.
    ///
    /// A place that isn't marked any more is left alone: someone else was first.
    ///
    /// # Errors
    ///
    /// The same as for [`undo`](Self::undo), also when a tool changed one of the places after `seen`.
    pub async fn undo_marks(
        &self,
        caller: &Caller,
        id: Id,
        seen: Version,
        places: Option<&[Place]>,
    ) -> Result<Unmarked> {
        until_written!(self.try_undo_marks(caller, id, seen, places))
    }

    async fn try_undo_marks(
        &self,
        caller: &Caller,
        id: Id,
        seen: Version,
        places: Option<&[Place]>,
    ) -> Result<Unmarked> {
        let (access, before) = self.load_for(caller, id, Action::History).await?;
        let past = Past::load(self.storage, &self.elements, id).await?;
        let (kept_before, kept_record) = kept::load(self.storage, id).await?;
        let seen = past.position(seen)?;
        let Some(walk) = Walk::through(&past, &kept_before, past.infos.len(), &self.effort).await? else {
            let entry = self.view(&access, &before).await?;
            return Ok(Unmarked { entry, change: None });
        };
        let places = places.map(|places| walk.with_what_they_need(&once(places)));
        let parts = walk.parts_of(places.as_deref());
        if parts.is_empty() {
            let entry = self.view(&access, &before).await?;
            return Ok(Unmarked { entry, change: None });
        }
        // What is where it was needs no undoing, which others could be in the way of. All moves together do: one is
        // made up for by another.
        let made_up_for = walk.made_up_for();
        let reverted = |part: &&Part| places.is_none() || !made_up_for.contains(part);
        let last = past.infos[..seen].last().map(|info| info.hlc);
        let unseen = parts
            .iter()
            .filter(reverted)
            .filter(|part| Some(walk.open[*part].last) > last);
        let clashes = walk.clashes(unseen);
        if !clashes.is_empty() {
            return Err(self
                .overtaken(&before.state.post.post_type, before.version, clashes)
                .await?);
        }

        let mut changes: BTreeMap<Id, BTreeSet<Part>> = BTreeMap::new();
        for part in parts.iter().filter(reverted) {
            for change in &walk.open[part].changes {
                changes.entry(*change).or_default().insert(part.clone());
            }
        }
        let its = past
            .infos
            .iter()
            .filter(|info| changes.contains_key(&info.operation_id));
        for info in its {
            check_own(&access, &before, &info.actor)?;
        }
        let after = if parts.contains(&Part::Live) {
            // Without the making of it there is no entry, so all of it goes.
            let all = walk
                .open
                .values()
                .flat_map(|open| open.changes.iter().copied())
                .collect();
            self.without(&before, &past, &all).await?
        } else {
            self.without_parts(&before, &past, &changes, &walk).await?
        };
        let has_effect = check_effect(&access, &before.state, &after)?;
        let mut builder = self.builder(access.actor(), &[&before])?;
        let writing = Writing {
            before: &before,
            after,
            action: UNDO,
            known: true,
            supersede: false,
        };
        let written = self.stage(&access, &mut builder, writing).await?;
        // A person has said what they think of it, also when others around it have moved, so that it isn't quite
        // where it was.
        if !access.is_ai() {
            // All of it up to now, also what the tools took back themselves: half of that would show as a change.
            let mut kept = kept_before.clone();
            let end = past.infos.last().map(|info| info.hlc).ok_or(Error::NotFound)?;
            for part in &parts {
                keep_part(&mut kept, part, end);
            }
            if places.is_none() {
                if walk.hides {
                    let there = walk.now.body.page.elements().map(crate::page::Element::id);
                    there.for_each(|id| kept.keep(kept_as(&Part::Block(id, What::Moved)), end));
                } else {
                    kept.keep_all(end);
                }
            }
            if !has_effect {
                builder.does(id, UNDO);
                builder.require(Guard::unchanged(&before.post_record))?;
            }
            kept::put(&mut builder, kept_record.as_ref(), &kept)?;
        }
        let changes = builder.build();
        if !changes.is_empty() {
            self.storage.apply(&changes).await?;
        }
        Ok(Unmarked {
            entry: self.view(&access, &written).await?,
            change: has_effect.then_some(changes.operation_id),
        })
    }

    /// The entry without these parts of these changes, one change at a time from the newest.
    async fn without_parts(
        &self,
        now: &Loaded,
        past: &Past<'_, S>,
        changes: &BTreeMap<Id, BTreeSet<Part>>,
        walk: &Walk,
    ) -> Result<State> {
        let nothing = Return::default();
        let operation = |run: &Range<usize>| past.infos[run.start].operation_id;
        let returned = |run: &Range<usize>| walk.returns.get(&operation(run)).unwrap_or(&nothing);
        let mut state = now.state.clone();
        let steps = past.runs(
            |info| changes.contains_key(&info.operation_id),
            |one, other| one.operation_id == other.operation_id,
        );
        let version = |count| past.version_after(count).ok_or(Error::NotFound);
        let mut wanted = Vec::new();
        for run in &steps {
            wanted.extend([version(run.end)?, version(run.start)?]);
            wanted.extend(returned(run).last_in.keys());
        }
        let mut states = past.states(wanted);
        let first = steps.iter().map(|run| run.end).min();
        for run in steps {
            // There can be hundreds of them, and others don't wait for all.
            turn().await;
            let after = states.at(version(run.end)?).await?;
            let mut before = states.at(version(run.start)?).await?;
            let mut parts = changes[&operation(&run)].clone();
            let Return {
                last_in,
                missing,
                had,
                inside_new,
            } = returned(&run);
            // What came inside something new goes with it.
            let new = |id: &BlockId| {
                let holder = inside_new.get(id).unwrap_or(id);
                missing.contains(holder) && parts.contains(&Part::Block(*holder, What::Added))
            };
            let new: BTreeSet<BlockId> = last_in.values().flatten().copied().filter(new).collect();
            parts.extend(new.iter().map(|id| Part::Block(*id, What::Added)));
            if !last_in.is_empty() {
                // As when the marks were found: what came back was there all the time.
                let mut sources = Vec::new();
                for (version, ids) in last_in {
                    let state = states.at(*version).await?;
                    let ids = ids.iter().filter(|id| !new.contains(id));
                    sources.extend(ids.map(|id| (*id, Arc::clone(&state))));
                }
                sources.sort_by_key(|(id, _)| *id);
                let pages: Vec<_> = sources.iter().map(|(id, state)| (*id, &state.body.page)).collect();
                before = before.with_page(before.body.page.with_from(&pages, had).0);
                // An element goes back into what is still gone, so that has to be there first.
                let gone = missing.iter().map(|id| Part::Block(*id, What::Removed));
                parts.extend(gone.filter(|part| changes.values().any(|parts| parts.contains(part))));
            }
            match state.body.revert(&before.body, &after.body, Some(&parts))? {
                Ok(body) => state.body = body,
                Err(parts) => {
                    let wanted = before.body.clone();
                    return Err(self.clash(now, past, run.end, InTheWay { wanted, parts }).await?);
                }
            }
        }
        // Next to what was there then isn't always where people had it: more can be gone or moved.
        let is_placed = |part: &&Part| matches!(part, Part::Block(_, What::Moved | What::Removed));
        let placed = changes.values().flatten().filter(is_placed).filter_map(Part::block);
        let had = walk.had.body.page.arrangement();
        state.body.page = state.body.page.arranged(&placed.collect(), &had);
        // Each text is one from the history now, as it was before one of these changes. What the marks say of its words is
        // for showing, and nothing is ever stored from that (record 0006, "As built").
        match state.body.page.clone().checked() {
            Ok(page) => state.body.page = page,
            // Such as a paragraph that goes back into a quote, when someone has made it a heading since.
            Err(Error::Invalid(_)) => {
                let wanted = walk.had.body.clone();
                let parts = changes.values().flatten().collect::<BTreeSet<_>>();
                let parts = parts.into_iter().cloned().collect();
                let start = first.ok_or(Error::NotFound)?;
                return Err(self.clash(now, past, start, InTheWay { wanted, parts }).await?);
            }
            Err(error) => return Err(error),
        }
        Ok(state)
    }
}
