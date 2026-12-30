//! Values that are inside others: in a group, or in the rows of a repeater, flexible content or a gallery (record 0015,
//! decisions 22 to 24).
//!
//! Every row has an id, under [`ROW_ID`], and keeps it wherever it goes. So a value has a place that stays the same when rows
//! come, go and move: `address.street`, or `ingredients.#k3v9x2m7qa.grams`. Two versions are compared by those places, and what
//! two people did in different rows, or in different fields of one row, is kept.
//!
//! What differs is found without the definitions, so that it can be told of old versions too, whose fields may be gone.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use super::definition::LAYOUT;
use super::{Field, FieldType, Fields, rich_text};
use crate::page::BlockId;
use crate::{Error, Id, Result};

/// What a row says its id under. No field can be called that, because names start with a letter.
pub const ROW_ID: &str = "_id";

type Values = Map<String, Json>;

/// Something that differs between two versions.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difference {
    /// The value at this place, which can be a row that is only in one of them.
    At(String),
    /// The order of the rows at this place.
    Order(String),
}

/// Where a row goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowPlace {
    /// Before this row.
    Before(String),
    /// After this row.
    After(String),
    /// First in what holds rows.
    StartOf(String),
    /// Last in it.
    EndOf(String),
}

pub fn row_id(row: &Json) -> Option<&str> {
    row.as_object()?.get(ROW_ID)?.as_str()
}

/// The rows in a value, when it has any and all of them have an id.
fn rows_in(value: &Json) -> Option<&Vec<Json>> {
    let rows = value.as_array()?;
    (!rows.is_empty() && rows.iter().all(|row| row_id(row).is_some())).then_some(rows)
}

/// Whether a value is one thing although it's an object: a text with formatting, a link, or a picture with what is said about it.
fn is_whole(value: &Values) -> bool {
    let only = |known: &[&str]| value.keys().all(|key| key == ROW_ID || known.contains(&key.as_str()));
    let is_id = |value: &Json| value.as_str().is_some_and(|text| text.parse::<Id>().is_ok());
    rich_text::is_one(value)
        || (value.get("picture").is_some_and(is_id) && only(&["picture", "description", "decorative", "only_shared"]))
        || (value.get("url").is_some_and(Json::is_string) && only(&["url", "text", "new_tab"]))
}

/// The place of the row `id` in the list at `list`.
fn row_in(list: &str, id: &str) -> String {
    format!("{list}.#{id}")
}

fn join(place: &str, name: &str) -> String {
    if place.is_empty() {
        name.to_owned()
    } else {
        format!("{place}.{name}")
    }
}

/// The place that this one is in, and its name there.
pub fn split(place: &str) -> (&str, &str) {
    place.rsplit_once('.').unwrap_or(("", place))
}

/// The field of the entry that a place is in.
pub fn field_of(place: &str) -> &str {
    place.split_once('.').map_or(place, |(field, _)| field)
}

/// Whether `inner` is a place inside `outer`.
pub fn is_inside(inner: &str, outer: &str) -> bool {
    inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('.'))
}

/// The value at a place.
pub fn at<'a>(values: &'a Values, place: &str) -> Option<&'a Json> {
    let mut names = place.split('.');
    let first = values.get(names.next()?)?;
    names.try_fold(first, |value, name| match value {
        Json::Object(object) => object.get(name),
        Json::Array(rows) => {
            let id = name.strip_prefix('#')?;
            rows.iter().find(|row| row_id(row) == Some(id))
        }
        _ => None,
    })
}

fn at_mut<'a>(values: &'a mut Values, place: &str) -> Option<&'a mut Json> {
    let mut names = place.split('.');
    let first = values.get_mut(names.next()?)?;
    names.try_fold(first, |value, name| match value {
        Json::Object(object) => object.get_mut(name),
        Json::Array(rows) => {
            let id = name.strip_prefix('#')?;
            rows.iter_mut().find(|row| row_id(row) == Some(id))
        }
        _ => None,
    })
}

/// Every id of a row in `value`, with the place of the row, which is at `place` itself.
fn each_row(value: &Json, place: &str, found: &mut impl FnMut(&str, String)) {
    match value {
        Json::Object(object) => {
            for (name, value) in object {
                each_row(value, &join(place, name), found);
            }
        }
        Json::Array(rows) => {
            for row in rows {
                if let Some(id) = row_id(row) {
                    let place = row_in(place, id);
                    each_row(row, &place, found);
                    found(id, place);
                }
            }
        }
        _ => {}
    }
}

/// The ids of all rows.
pub fn ids(values: &Values) -> BTreeSet<BlockId> {
    let mut all = BTreeSet::new();
    for value in values.values() {
        each_row(value, "", &mut |id, _| all.extend(id.parse::<BlockId>()));
    }
    all
}

/// A place as it is now. A row that is somewhere else in the same field by now is found there, so that what somebody writes in
/// it while somebody else moves it is kept. `None` when the row is gone.
pub fn now(values: &Values, place: &str) -> Option<String> {
    let mut found = String::new();
    for name in place.split('.') {
        let next = join(&found, name);
        let Some(id) = name.strip_prefix('#').filter(|_| at(values, &next).is_none()) else {
            found = next;
            continue;
        };
        let field = field_of(place);
        let mut places = Vec::new();
        each_row(values.get(field)?, field, &mut |one, place| {
            if one == id {
                places.push(place);
            }
        });
        let [only] = places.as_slice() else { return None };
        found.clone_from(only);
    }
    Some(found)
}

/// Give every row an id that has none, or the one of another. In a list, a row without one is the one that was in its place, as
/// for a caller that sends the whole list again. Otherwise its id comes from its place, so that a list that was stored without
/// them has the same ids each time it's read.
pub fn with_ids(value: &mut Json, was: Option<&Json>, place: &str, taken: &mut BTreeSet<BlockId>) {
    match value {
        Json::Object(object) if rich_text::is_one(object) => {}
        Json::Object(object) => {
            for (name, value) in object {
                if name != ROW_ID {
                    let was = was.and_then(|was| was.get(name));
                    with_ids(value, was, &join(place, name), taken);
                }
            }
        }
        Json::Array(rows) if !rows.is_empty() && rows.iter().all(Json::is_object) => {
            let before = was.and_then(rows_in);
            let mut known: BTreeSet<BlockId> = BTreeSet::new();
            let mut own: Vec<Option<BlockId>> = Vec::with_capacity(rows.len());
            for row in rows.iter() {
                let id = row_id(row).and_then(|id| id.parse::<BlockId>().ok());
                own.push(id.filter(|id| known.insert(*id)));
            }
            for (index, (row, id)) in rows.iter_mut().zip(own).enumerate() {
                let there = || {
                    let id = before?.get(index).and_then(row_id)?.parse::<BlockId>().ok()?;
                    known.insert(id).then_some(id)
                };
                let id = id
                    .or_else(there)
                    .unwrap_or_else(|| BlockId::for_place(&join(place, &index.to_string()), taken));
                known.insert(id);
                taken.insert(id);
                let was = before.and_then(|rows| rows.iter().find(|row| row_id(row) == Some(id.as_str())));
                if let Json::Object(object) = row
                    && object.get(ROW_ID).and_then(Json::as_str) != Some(id.as_str())
                    && object
                        .get(ROW_ID)
                        .is_none_or(|id| id.as_str().is_some_and(|id| id.parse::<BlockId>().is_ok()))
                {
                    object.insert(ROW_ID.into(), id.as_str().into());
                }
                with_ids(row, was, &row_in(place, id.as_str()), taken);
            }
        }
        _ => {}
    }
}

/// Give the rows in `row` ids of their own, because it's a copy of one that stays. `first` is the one of the row itself.
pub fn as_copy(row: &mut Json, first: BlockId, taken: &mut BTreeSet<BlockId>) {
    fn inside(value: &mut Json, first: BlockId, taken: &mut BTreeSet<BlockId>) {
        match value {
            Json::Object(object) => object.values_mut().for_each(|value| inside(value, first, taken)),
            Json::Array(rows) => {
                for row in rows {
                    if let Some(id) = row_id(row).and_then(|id| id.parse::<BlockId>().ok()) {
                        let id = first.for_copy_of(id, taken);
                        taken.insert(id);
                        row[ROW_ID] = id.as_str().into();
                    }
                    inside(row, first, taken);
                }
            }
            _ => {}
        }
    }
    inside(row, first, taken);
    row[ROW_ID] = first.as_str().into();
    taken.insert(first);
}

/// Everything that differs between two versions, each thing at the innermost place that both have.
pub fn differences(was: &Values, now: &Values) -> BTreeSet<Difference> {
    let mut found = BTreeSet::new();
    in_objects(was, now, "", &mut found);
    found
}

/// What differs in a row that was in another list before, each with its place as it is `now`. `None` when it wasn't.
pub fn moved(was: &Values, now: &Values, row: &str) -> Option<BTreeSet<Difference>> {
    split(row).1.strip_prefix('#')?;
    if at(was, row).is_some() {
        return None;
    }
    let (before, after) = (at(was, &self::now(was, row)?)?, at(now, row)?);
    let mut found = BTreeSet::new();
    in_objects(before.as_object()?, after.as_object()?, row, &mut found);
    Some(found)
}

fn in_objects(was: &Values, now: &Values, place: &str, found: &mut BTreeSet<Difference>) {
    let names: BTreeSet<&String> = was.keys().chain(now.keys()).filter(|name| *name != ROW_ID).collect();
    for name in names {
        between(
            was.get(name).unwrap_or(&Json::Null),
            now.get(name).unwrap_or(&Json::Null),
            &join(place, name),
            found,
        );
    }
}

fn between(was: &Json, now: &Json, place: &str, found: &mut BTreeSet<Difference>) {
    if was == now {
        return;
    }
    let empty = Map::new();
    let as_group = |value: &'_ Json| match value {
        Json::Object(object) if !is_whole(object) => Some(object.clone()),
        Json::Null => Some(empty.clone()),
        _ => None,
    };
    let none = Vec::new();
    let as_rows = |value| match value {
        &Json::Null => Some(&none),
        value => rows_in(value),
    };
    if let (Some(was), Some(now)) = (as_rows(was), as_rows(now)) {
        in_rows(was, now, place, found);
    } else if let (Some(was), Some(now)) = (as_group(was), as_group(now)) {
        in_objects(&was, &now, place, found);
    } else {
        found.insert(Difference::At(place.to_owned()));
    }
}

fn in_rows(was: &[Json], now: &[Json], place: &str, found: &mut BTreeSet<Difference>) {
    fn by_id(rows: &[Json]) -> BTreeMap<&str, &Json> {
        rows.iter().filter_map(|row| Some((row_id(row)?, row))).collect()
    }
    let (before, after) = (by_id(was), by_id(now));
    for id in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        let place = row_in(place, id);
        let both = before.get(id).zip(after.get(id));
        match both.and_then(|(was, now)| Some((was.as_object()?, now.as_object()?))) {
            Some((was, now)) if was.get(LAYOUT) == now.get(LAYOUT) && !is_whole(was) && !is_whole(now) => {
                in_objects(was, now, &place, found);
            }
            Some((was, now)) if was == now => {}
            _ => drop(found.insert(Difference::At(place))),
        }
    }
    if !in_same_order(was, now) {
        found.insert(Difference::Order(place.to_owned()));
    }
}

/// Whether the rows that both have are in the same order.
fn in_same_order(one: &[Json], other: &[Json]) -> bool {
    fn common<'a>(rows: &'a [Json], others: &'a [Json]) -> impl Iterator<Item = &'a str> {
        let others: BTreeSet<&str> = others.iter().filter_map(row_id).collect();
        rows.iter().filter_map(row_id).filter(move |id| others.contains(id))
    }
    common(one, other).eq(common(other, one))
}

fn rows_at<'a>(values: &'a Values, place: &str) -> &'a [Json] {
    at(values, place)
        .and_then(rows_in)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The ids of the rows at a place, in order.
pub fn order(values: &Values, place: &str) -> Json {
    rows_at(values, place).iter().filter_map(row_id).collect()
}

/// Whether both say the same about something that can differ.
pub fn is_same(one: &Values, other: &Values, what: &Difference) -> bool {
    match what {
        Difference::At(place) => at(one, place) == at(other, place),
        Difference::Order(place) => in_same_order(rows_at(one, place), rows_at(other, place)),
    }
}

/// Put `value` at a place, or take away what is there when it's `null`.
///
/// # Errors
///
/// Returns an error when the row that it's in isn't there, or what it's in can't hold anything.
pub fn set(values: &mut Values, place: &str, value: Json) -> Result<()> {
    let (holder, name) = split(place);
    if holder.is_empty() {
        if value.is_null() {
            values.remove(name);
        } else {
            values.insert(name.to_owned(), value);
        }
        return Ok(());
    }
    if !can_hold(values, place) {
        return if value.is_null() { Ok(()) } else { Err(gone(holder)) };
    }
    if at(values, holder).is_none() {
        if value.is_null() {
            return Ok(());
        }
        set(values, holder, Json::Object(Map::new()))?;
    }
    match at_mut(values, holder) {
        Some(Json::Object(object)) if value.is_null() => drop(object.remove(name)),
        Some(Json::Object(object)) => drop(object.insert(name.to_owned(), value)),
        Some(Json::Array(rows)) => match place_of(rows, name) {
            Some(index) if value.is_null() => drop(rows.remove(index)),
            Some(index) => {
                let mut value = value;
                if !value.is_object() {
                    return Err(Error::Invalid(format!(
                        "the row `{place}` must be an object with its fields"
                    )));
                }
                value[ROW_ID] = name.trim_start_matches('#').into();
                rows[index] = value;
            }
            None if value.is_null() => {}
            None => return Err(gone(place)),
        },
        _ => return Err(Error::Invalid(format!("`{holder}` has no fields inside it"))),
    }
    tidy(values, holder);
    Ok(())
}

/// Where the row called `name` in a place is.
fn place_of(rows: &[Json], name: &str) -> Option<usize> {
    let id = name.strip_prefix('#')?;
    rows.iter().position(|row| row_id(row) == Some(id))
}

pub fn gone(place: &str) -> Error {
    Error::ReadAgain(format!(
        "there is no row `{place}`. Somebody may have taken it away, or put it somewhere else. Read the entry again, and go on \
         from the version you get"
    ))
}

/// Take away a group or a list that has become empty, and what is empty then. A row stays.
fn tidy(values: &mut Values, place: &str) {
    let mut place = place.to_owned();
    while !place.is_empty() {
        let is_empty = match at(values, &place) {
            Some(Json::Object(object)) => object.is_empty(),
            Some(Json::Array(rows)) => rows.is_empty(),
            _ => false,
        };
        if !is_empty {
            return;
        }
        let (holder, name) = split(&place);
        match at_mut(values, holder) {
            Some(Json::Object(object)) => drop(object.remove(name)),
            _ if holder.is_empty() => drop(values.remove(name)),
            _ => return,
        }
        place = holder.to_owned();
    }
}

/// Put a row somewhere. Gives its place.
///
/// # Errors
///
/// Returns an error when that isn't there, or can't hold rows.
pub fn insert(values: &mut Values, row: Json, to: &RowPlace) -> Result<String> {
    let id = row_id(&row).unwrap_or_default().to_owned();
    let (list, index) = match to {
        RowPlace::StartOf(list) | RowPlace::EndOf(list) => {
            let list = now(values, list).ok_or_else(|| gone(list))?;
            match at(values, &list) {
                None => {}
                Some(Json::Array(rows)) if rows.iter().all(|row| row_id(row).is_some()) => {}
                Some(_) => return Err(Error::Invalid(format!("`{list}` has no rows"))),
            }
            let index = if matches!(to, RowPlace::StartOf(_)) {
                0
            } else {
                usize::MAX
            };
            (list, index)
        }
        RowPlace::Before(row) | RowPlace::After(row) => {
            let place = now(values, row).ok_or_else(|| gone(row))?;
            let (list, id) = split(&place);
            let index = at(values, list)
                .and_then(Json::as_array)
                .ok_or_else(|| Error::Invalid(format!("`{row}` isn't a row")))?
                .as_slice();
            let index = place_of(index, id).ok_or_else(|| Error::Invalid(format!("`{row}` isn't a row")))?;
            (list.to_owned(), index + usize::from(matches!(to, RowPlace::After(_))))
        }
    };
    put_in(values, &list, index, row)?;
    Ok(row_in(&list, &id))
}

fn put_in(values: &mut Values, list: &str, index: usize, row: Json) -> Result<()> {
    if let Some(Json::Array(rows)) = at_mut(values, list) {
        rows.insert(index.min(rows.len()), row);
        return Ok(());
    }
    set(values, list, Json::Array(vec![row]))
}

/// Take a row away. Gives it.
///
/// # Errors
///
/// Returns an error when it isn't there.
pub fn remove(values: &mut Values, row: &str) -> Result<Json> {
    let place = now(values, row).ok_or_else(|| gone(row))?;
    let (list, id) = split(&place);
    let list = list.to_owned();
    let not_one = || Error::Invalid(format!("`{row}` isn't a row"));
    let rows = at_mut(values, &list).and_then(Json::as_array_mut).ok_or_else(not_one)?;
    let index = place_of(rows, id).ok_or_else(not_one)?;
    let gone = rows.remove(index);
    tidy(values, &list);
    Ok(gone)
}

/// Move a row. Gives its place.
///
/// # Errors
///
/// Returns an error when it or where it goes isn't there, or is inside it.
pub fn move_to(values: &mut Values, row: &str, to: &RowPlace) -> Result<String> {
    let place = now(values, row).ok_or_else(|| gone(row))?;
    let (RowPlace::Before(next) | RowPlace::After(next) | RowPlace::StartOf(next) | RowPlace::EndOf(next)) = to;
    let next = now(values, next).ok_or_else(|| gone(next))?;
    if next == place && matches!(to, RowPlace::Before(_) | RowPlace::After(_)) {
        return Ok(place);
    }
    if next == place || is_inside(&next, &place) {
        return Err(Error::Invalid(format!("the row `{row}` can't go into itself")));
    }
    if field_of(&next) != field_of(&place) {
        return Err(Error::Invalid(format!("the row `{row}` can't go into another field")));
    }
    let moved = remove(values, &place)?;
    insert(values, moved, to)
}

/// Make this the same as in `other`. A row comes after the one that it followed there. What is in a row that isn't here is left out.
pub fn take(values: &mut Values, what: &Difference, other: &Values) {
    match what {
        Difference::At(place) => {
            let theirs = at(other, place).cloned().unwrap_or(Json::Null);
            let (list, id) = split(place);
            if id.starts_with('#') && !theirs.is_null() && at(values, place).is_none() {
                let before = rows_at(other, list)
                    .iter()
                    .filter_map(row_id)
                    .take_while(|one| *one != &id[1..]);
                let here: Vec<&str> = rows_at(values, list).iter().filter_map(row_id).collect();
                let last = before.filter_map(|one| here.iter().position(|id| *id == one)).last();
                let index = last.map_or(0, |index| index + 1);
                if can_hold(values, list) {
                    let _ = put_in(values, list, index, theirs);
                }
            } else if theirs.is_null() || can_hold(values, place) {
                let _ = set(values, place, theirs);
            }
        }
        Difference::Order(place) => {
            let wanted: Vec<String> = rows_at(other, place)
                .iter()
                .filter_map(row_id)
                .map(str::to_owned)
                .collect();
            let Some(rows) = at_mut(values, place).and_then(Json::as_array_mut) else {
                return;
            };
            let mut common: Vec<Json> = Vec::new();
            for id in &wanted {
                common.extend(rows.iter().find(|row| row_id(row) == Some(id)).cloned());
            }
            let mut next = common.into_iter();
            for row in rows {
                if row_id(row).is_some_and(|id| wanted.iter().any(|one| one == id))
                    && let Some(other) = next.next()
                {
                    *row = other;
                }
            }
        }
    }
}

/// Whether the rows that a place is in are there.
fn can_hold(values: &Values, place: &str) -> bool {
    let mut holder = split(place).0;
    while !holder.is_empty() {
        let (around, name) = split(holder);
        if name.starts_with('#') {
            return at(values, holder).is_some();
        }
        holder = around;
    }
    true
}

/// What two made of the same list of values, such as the entries that a field points at. What either took away is gone, and what
/// they added is there. When both have changed the order, it's `mine`.
pub fn lists_together(base: &Json, mine: &Json, theirs: &Json) -> Option<Json> {
    let list = |value: &Json| match value {
        Json::Null => Some(Vec::new()),
        Json::Array(list) => Some(list.clone()),
        _ => None,
    };
    let (base, mine, theirs) = (list(base)?, list(mine)?, list(theirs)?);
    let mut both: Vec<Json> = mine
        .iter()
        .filter(|one| !base.contains(one) || theirs.contains(one))
        .cloned()
        .collect();
    let mut last = None;
    for one in &theirs {
        if !mine.contains(one) && !base.contains(one) {
            let index = last
                .and_then(|last| both.iter().position(|one| one == last))
                .map_or(0, |index| index + 1);
            both.insert(index, one.clone());
        }
        last = both.contains(one).then_some(one).or(last);
    }
    Some(if both.is_empty() { Json::Null } else { Json::Array(both) })
}

impl Fields {
    /// The field at a place in `values`.
    pub fn at<'a>(&'a self, values: &Values, place: &str) -> Option<&'a Field> {
        let mut here = field_of(place).to_owned();
        let mut field = self.get(&here)?;
        for name in place.split('.').skip(1) {
            here = join(&here, name);
            if name.starts_with('#') {
                continue;
            }
            let fields = match &field.ty {
                FieldType::Group(fields) | FieldType::Repeater { fields, .. } => fields,
                FieldType::FlexibleContent { layouts, .. } => {
                    let layout = at(values, split(&here).0)?.get(LAYOUT)?.as_str()?;
                    &layouts.iter().find(|one| one.name == layout)?.fields
                }
                _ => return None,
            };
            field = fields.iter().find(|field| field.name == name)?;
        }
        (!split(&here).1.starts_with('#')).then_some(field)
    }

    /// Take the pictures and files with these ids out of `values`, wherever they are.
    pub fn lose(&self, values: &mut Values, lost: &BTreeSet<Id>) {
        lose(&self.0, values, lost);
    }
}

fn lose(fields: &[Field], values: &mut Values, lost: &BTreeSet<Id>) {
    let is_lost = |value: Option<&Json>| {
        value
            .and_then(Json::as_str)
            .and_then(|id| id.parse().ok())
            .is_some_and(|id: Id| lost.contains(&id))
    };
    for field in fields {
        let Some(value) = values.get_mut(&field.name) else {
            continue;
        };
        let is_empty = match (&field.ty, &mut *value) {
            (FieldType::Image, value) => is_lost(value.get("picture")),
            (FieldType::File, value) => is_lost(Some(value)),
            (FieldType::Gallery, Json::Array(rows)) => {
                rows.retain(|row| !is_lost(row.get("picture")));
                rows.is_empty()
            }
            (FieldType::Group(fields), Json::Object(values)) => {
                lose(fields, values, lost);
                values.is_empty()
            }
            (FieldType::Repeater { fields, .. }, Json::Array(rows)) => {
                rows.iter_mut()
                    .filter_map(Json::as_object_mut)
                    .for_each(|row| lose(fields, row, lost));
                false
            }
            (FieldType::FlexibleContent { layouts, .. }, Json::Array(rows)) => {
                for row in rows.iter_mut().filter_map(Json::as_object_mut) {
                    let name = row.get(LAYOUT).and_then(Json::as_str);
                    if let Some(layout) = layouts.iter().find(|layout| Some(layout.name.as_str()) == name) {
                        lose(&layout.fields, row, lost);
                    }
                }
                false
            }
            _ => false,
        };
        if is_empty {
            values.remove(&field.name);
        }
    }
}
