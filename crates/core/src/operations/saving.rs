//! A save from a window that somebody writes in. An answer can get lost on its way, and others write at the same time. So
//! the window says two things that nobody can work out afterwards (record 0005, step 4):
//!
//! - **Which save it is.** It's done once. When the same one comes again, it gets the same answer again.
//! - **What it stands on**, for each part that it changes: what that person had on the screen. Then it's certain
//!   whether they write over something that they haven't seen, also when autosaves have replaced each other since.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::EntryEdit;
use super::body::{Body, Clash, Part};
use crate::changeset::Saved;
use crate::page::{BlockId, Edit, Element, Elements, Page, Text, What, together};
use crate::schema::{FieldType, Fields, rich_text, rows};
use crate::{Actor, Error, Id, Result, Timestamp};

/// What a window says about a save.
#[derive(Debug, Clone, PartialEq)]
pub struct Save {
    /// The window. It makes this up when it opens.
    pub window: Id,
    /// Which of its saves this is. Each has a higher number than the one before.
    pub number: u64,
    seen: Seen,
}

/// What somebody had seen of the parts that they change.
#[derive(Debug, Clone, PartialEq, Default)]
struct Seen {
    /// The parts besides the page.
    parts: BTreeMap<Part, Json>,
    elements: BTreeMap<BlockId, Element>,
}

impl Save {
    /// Read it from what the window sends: `window`, `number` and `seen`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it's anything else.
    pub fn from_json(json: &Json, elements: &Elements) -> Result<Self> {
        let says = || Error::Invalid("a `save` has the `window`, a `number` from 1, and what was `seen`".into());
        let members = json.as_object().filter(|members| members.len() == 3).ok_or_else(says)?;
        let window = members.get("window").and_then(Json::as_str).ok_or_else(says)?;
        let number = members.get("number").and_then(Json::as_u64);
        let number = number.filter(|number| (1..=i64::MAX.unsigned_abs()).contains(number));
        Ok(Self {
            window: window.parse()?,
            number: number.ok_or_else(says)?,
            seen: Seen::from_json(members.get("seen").ok_or_else(says)?, elements)?,
        })
    }

    /// It with what came of it, to remember along with the change.
    pub(super) fn done(&self, entry: Id, person: Id, answer: Json) -> Saved {
        Saved {
            window: self.window,
            number: self.number,
            entry,
            person,
            answer,
        }
    }

    /// The answer that this save got, when it's done already. `last` is the last one from its window.
    pub(super) fn answer_in(&self, last: Option<Saved>, entry: Id, person: Id) -> Result<Option<Json>> {
        let Some(last) = last else {
            return Ok(None);
        };
        if (last.entry, last.person) != (entry, person) {
            return Err(Error::Invalid(
                "this `window` belongs to another entry or person".into(),
            ));
        }
        match last.number.cmp(&self.number) {
            std::cmp::Ordering::Less => Ok(None),
            std::cmp::Ordering::Equal => Ok(Some(last.answer)),
            std::cmp::Ordering::Greater => Err(Error::Invalid(
                "this window has saved something later already, and nothing was done".into(),
            )),
        }
    }

    /// The `edits` of this save with what others have written in the same texts meanwhile, which are in `now`, and the elements of those
    /// texts. Where both have changed the same words, the edit stays as it is, and [writes over](Self::writes_over) what they wrote.
    ///
    /// So with the text of a field, and with a list of entries that a field points at.
    pub(super) fn with_others(
        &self,
        edits: &[EntryEdit],
        now: &Body,
        schema: &Fields,
    ) -> Option<(Vec<EntryEdit>, BTreeSet<Part>)> {
        let on_text = |edit: &EntryEdit| match edit {
            EntryEdit::Page(Edit::ReplaceText { block, .. } | Edit::SetMarks { block, .. }) => Some(*block),
            _ => None,
        };
        let mut both = BTreeSet::new();
        let mut made = edits.to_vec();
        for edit in &mut made {
            if let EntryEdit::Field(name, value) = edit {
                let place = rows::now(&now.fields, name).unwrap_or_else(|| name.clone());
                let is_once = |one: &&EntryEdit| matches!(one, EntryEdit::Field(other, _) if other == name);
                if edits.iter().filter(is_once).count() == 1
                    && let Some(seen) = self.seen.parts.get(&Part::Field(name.clone()))
                    && let Some(together) = field_with_theirs(seen, value, now, &place, schema)
                {
                    *value = together;
                    both.insert(Part::Field(place));
                }
                continue;
            }
            // Somebody who says the same text twice in one save doesn't stand on what they had seen the second time.
            let is_once = |id: &BlockId| edits.iter().filter(|one| on_text(one) == Some(*id)).count() == 1;
            if let Some(block) = on_text(edit).filter(is_once)
                && let Some(text) = self.with_theirs(edit, block, &now.page)
            {
                both.insert(Part::Block(block, What::Text));
                *edit = EntryEdit::Page(Edit::ReplaceText {
                    block,
                    text: text.as_str().to_owned(),
                    marks: text.marks().to_vec(),
                });
            }
        }
        (!both.is_empty()).then_some((made, both))
    }

    /// What they had seen of a part besides the page. A row can be somewhere else by now.
    fn seen_at(&self, part: &Part) -> Option<&Json> {
        let exact = self.seen.parts.get(part);
        exact.or_else(|| {
            let Part::Field(place) = part else { return None };
            let at = place.rfind('#')?;
            let mut all = self.seen.parts.iter().filter(|(other, _)| {
                let Part::Field(other) = other else { return false };
                other.rfind('#').is_some_and(|start| other[start..] == place[at..])
            });
            all.next().map(|(_, seen)| seen)
        })
    }

    /// What an `edit` makes of the text of `block`, with what others have made of it. Nothing when nobody has, or when both can't be.
    fn with_theirs(&self, edit: &EntryEdit, block: BlockId, now: &Page) -> Option<Text> {
        let (seen, theirs) = (self.seen.elements.get(&block)?.text()?, now.get(block)?.text()?);
        if seen == theirs {
            return None;
        }
        let mine = match edit {
            EntryEdit::Page(Edit::ReplaceText { text, marks, .. }) => Text::new(text.clone(), marks.clone()),
            EntryEdit::Page(Edit::SetMarks { marks, .. }) => Text::new(seen.as_str().to_owned(), marks.clone()),
            _ => return None,
        };
        together(&seen, &mine.ok()?, &theirs)
    }

    /// What this save writes over that whoever sends it hasn't seen. `now` is what is stored, `after` is what they make of
    /// it, and `who` says who changed a part. The texts of `both` have what everybody wrote.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ReadAgain`] when it takes away an element that they haven't seen there. Whoever has seen it can
    /// decide where it goes.
    pub(super) fn writes_over(
        &self,
        touched: &BTreeSet<Part>,
        (now, after): (&Body, &Body),
        both: &BTreeSet<Part>,
        who: &dyn Fn(&Part) -> Option<(Actor, Timestamp)>,
    ) -> Result<Vec<Clash>> {
        let mut clashes = Vec::new();
        let mut differs = |part: Part| {
            let (theirs, yours) = (now.value(&part), after.value(&part));
            if theirs == yours {
                return;
            }
            let (by, at) = who(&part).unzip();
            clashes.push(Clash {
                part,
                theirs,
                yours,
                by,
                at,
            });
        };
        for part in touched {
            let Part::Block(id, what) = part else {
                if !both.contains(part) && self.seen_at(part).is_some_and(|seen| *seen != now.value(part)) {
                    differs(part.clone());
                }
                continue;
            };
            // What is new here has nothing under it.
            let Some(there) = now.page.get(*id) else {
                continue;
            };
            let seen = self.seen.elements.get(id);
            match (what, seen) {
                (What::Added | What::Moved, _) => {}
                (What::Text, _) if both.contains(part) => {}
                (What::Removed, None) => {
                    return Err(Error::ReadAgain(format!(
                        "somebody has put the element {id} in what this takes away. Read the entry again, and go on from the \
                         version you get"
                    )));
                }
                (What::Removed, Some(seen)) => {
                    for what in seen.changed(there) {
                        differs(Part::Block(*id, what));
                    }
                }
                (what, seen) => {
                    if seen.is_none_or(|seen| !seen.is_same_in(there, what)) {
                        differs(part.clone());
                    }
                }
            }
        }
        Ok(clashes)
    }
}

/// What a field makes of a text or a list, with what others have made of it. Nothing when nobody has, or when both can't be.
fn field_with_theirs(seen: &Json, mine: &Json, now: &Body, place: &str, schema: &Fields) -> Option<Json> {
    let theirs = rows::at(&now.fields, place).cloned().unwrap_or_default();
    if *seen == theirs || *seen == *mine || *mine == theirs {
        return None;
    }
    let plain = |value: &Json| match value {
        Json::Null => Some(Text::default()),
        value => value.as_str().map(|text| Text::plain(text.to_owned())),
    };
    match schema.at(&now.fields, place)?.ty {
        FieldType::Text { max_length, .. } => {
            let text = together(&plain(seen)?, &plain(mine)?, &plain(&theirs)?)?;
            let fits = max_length.is_none_or(|most| text.as_str().chars().count() as u64 <= most);
            fits.then(|| text.as_str().into())
        }
        FieldType::RichText => rich_text::both(seen, mine, &theirs),
        FieldType::Relation {
            multiple: true, max, ..
        } => {
            let list = rows::lists_together(seen, mine, &theirs)?;
            let count = list.as_array().map_or(0, Vec::len) as u64;
            max.is_none_or(|most| count <= most).then_some(list)
        }
        _ => None,
    }
}

impl Seen {
    fn from_json(json: &Json, elements: &Elements) -> Result<Self> {
        let says = || {
            Error::Invalid(
                "`seen` has the `title`, `slug`, `parent`, `fields` and `elements` that are changed, as they were"
                    .into(),
            )
        };
        let mut seen = Self::default();
        for (name, value) in json.as_object().ok_or_else(says)? {
            match name.as_str() {
                "title" => drop(seen.parts.insert(Part::Title, value.clone())),
                "slug" => drop(seen.parts.insert(Part::Slug, value.clone())),
                "parent" => drop(seen.parts.insert(Part::Parent, value.clone())),
                "fields" => {
                    let fields: &Map<String, Json> = value.as_object().ok_or_else(says)?;
                    let fields = fields.iter();
                    seen.parts
                        .extend(fields.map(|(name, value)| (Part::Field(name.clone()), value.clone())));
                }
                "elements" => {
                    for one in value.as_array().ok_or_else(says)? {
                        let element = Element::alone(one, elements)?;
                        seen.elements.insert(element.id(), element);
                    }
                }
                _ => return Err(says()),
            }
        }
        Ok(seen)
    }
}

/// What came of a save, without the entry: that is always sent as it is now.
pub(super) fn answer((elements, rows): (&[BlockId], &[String]), overwritten: &[Clash], others: &[Part]) -> Json {
    json!({
        "inserted": elements.iter().map(|id| id.as_str()).collect::<Json>(),
        "inserted_rows": rows,
        "overwritten": overwritten.iter().map(Clash::to_json).collect::<Json>(),
        "changed_by_others": others.iter().map(Part::to_json).collect::<Json>(),
    })
}
