//! The fields of a content type while somebody works on them (record 0015, decisions 34 to 38).
//!
//! It has the definitions that a field group stores, as rows: each field has an id under [`ROW_ID`], and so has each kind of row in
//! flexible content. So a field is the same one wherever it goes and whatever it's called, what two people do to different fields
//! is kept, and any change can be taken back, with what [`rows`](super::rows) does for the rows of an entry.
//!
//! Something can still be missing in it, such as the choices of a select. [`Form::lacks`] says what, and then it can't be
//! published yet.
//!
//! A field that nobody has named in code follows its label: `Phone number` is `phone_number`. Its values are stored under that name,
//! so it stays as soon as it's live.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::definition::{LAYOUT, MAX_DEPTH, MAX_FIELDS, TYPES};
use super::rich_text;
use super::rows::{self, ROW_ID, RowPlace, row_id};
use super::{CONTENT, Field, FieldType, Fields, MAIN_PICTURE};
use crate::page::BlockId;
use crate::ports::Rng;
use crate::record::validate_field_name;
use crate::{Error, Result};

/// Says that the name in code follows the label.
pub(crate) const FOLLOWS: &str = "_follows";
/// The names on the way to a field when it was published last: where entries have its values.
pub(crate) const LIVE: &str = "_live";
/// The list that everything is in.
pub const FIELDS: &str = "fields";
/// The kinds of row of flexible content.
const LAYOUTS: &str = "layouts";
/// The most characters of a name that is made from a label.
const LONGEST_NAME: usize = 40;

type Values = Map<String, Json>;

/// The fields of a type as somebody makes them. After an error from a change, it may be half done, and is thrown away.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form(Values);

/// What still has to be done to a field before it can be published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    /// It has no label.
    Label,
    /// It has no fields inside it.
    Fields,
    /// It has no kinds of row.
    Kinds,
    /// It has no choices.
    Choices,
}

impl Lack {
    /// Its name in JSON and in texts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Fields => "fields",
            Self::Kinds => "kinds",
            Self::Choices => "choices",
        }
    }
}

/// Where something in a form goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    /// Before this field.
    Before(String),
    /// After this field.
    After(String),
    /// First in this one, or first of all.
    StartOf(Option<String>),
    /// Last in this one, or last of all.
    EndOf(Option<String>),
}

/// What there is beside the form that somebody works on.
#[derive(Debug, Clone, Default)]
pub struct Beside {
    /// The fields that are published. What they are called and what they hold stays.
    pub live: Fields,
    /// Names, each with those on the way to it, that mean something: those of published fields, those that were taken away, whose
    /// values are still in the entries, and those that a plugin gave the same entries.
    pub taken: BTreeSet<String>,
}

/// What changing the settings of a field wrote over that whoever did it hadn't seen: the setting, and what it said.
pub type WrittenOver = Vec<(String, Json)>;

impl Form {
    /// The form of what is live. The same fields always have the same ids.
    #[must_use]
    pub fn of(fields: &[Field]) -> Self {
        fn with_ids(list: &mut [Json], above: &str, taken: &mut BTreeSet<BlockId>) {
            for one in list {
                let place = format!("{above}.{}", one["name"].as_str().unwrap_or_default());
                let id = BlockId::for_place(&place, taken);
                taken.insert(id);
                one[ROW_ID] = id.as_str().into();
                one[LIVE] = place.trim_start_matches('.').into();
                for inside in [FIELDS, LAYOUTS] {
                    if let Some(list) = one.get_mut(inside).and_then(Json::as_array_mut) {
                        with_ids(list, &place, taken);
                    }
                }
            }
        }
        let mut all: Vec<Json> = fields.iter().map(Field::to_json).collect();
        with_ids(&mut all, "", &mut BTreeSet::new());
        let mut form = Values::new();
        if !all.is_empty() {
            form.insert(FIELDS.into(), all.into());
        }
        Self(form)
    }

    /// Read a form as it's stored.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it isn't one.
    pub fn from_stored(json: &Json) -> Result<Self> {
        let form = match json {
            Json::Null => Self::default(),
            Json::Array(list) if list.is_empty() => Self::default(),
            list => Self([(FIELDS.to_owned(), list.clone())].into_iter().collect()),
        };
        form.fields()?;
        Ok(form)
    }

    /// The form as it's stored.
    #[must_use]
    pub fn to_stored(&self) -> Json {
        self.0.get(FIELDS).cloned().unwrap_or_else(|| json!([]))
    }

    /// Its rows, for comparing two of them and putting them together.
    pub const fn rows(&self) -> &Values {
        &self.0
    }

    pub fn from_rows(rows: Values) -> Result<Self> {
        let form = Self(rows);
        form.fields()?;
        Ok(form)
    }

    /// The definitions as somebody would write them, without the ids.
    #[must_use]
    pub fn definitions(&self) -> Json {
        fn without(value: &Json) -> Json {
            match value {
                Json::Array(list) => list.iter().map(without).collect(),
                Json::Object(object) => object
                    .iter()
                    .filter(|(key, _)| !key.starts_with('_'))
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            if key == "default" {
                                value.clone()
                            } else {
                                without(value)
                            },
                        )
                    })
                    .collect::<Map<_, _>>()
                    .into(),
                other => other.clone(),
            }
        }
        without(&self.to_stored())
    }

    /// The fields, of which some may lack something.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when a definition is wrong.
    pub fn fields(&self) -> Result<Vec<Field>> {
        Field::read_begun(&self.definitions())
    }

    /// The fields as they can be published.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when something is missing or wrong.
    pub fn whole_fields(&self) -> Result<Vec<Field>> {
        Field::read_new(&self.definitions())
    }

    /// The same form when it's published: from then on, every name stays.
    #[must_use]
    pub fn published(mut self) -> Self {
        fn settle(value: &mut Json) {
            match value {
                Json::Array(list) => list.iter_mut().for_each(settle),
                Json::Object(object) => {
                    object.remove(FOLLOWS);
                    object.values_mut().for_each(settle);
                }
                _ => {}
            }
        }
        self.0.values_mut().for_each(settle);
        let places: Vec<(String, String)> = self
            .walk()
            .into_iter()
            .map(|(place, _)| (format!("{place}.{LIVE}"), self.path(&place)))
            .collect();
        for (place, path) in places {
            // The row is there, because it was found a moment ago.
            let _ = rows::set(&mut self.0, &place, path.into());
        }
        self
    }

    /// Where the values of each field are that was published once, and where the field is now, by its id.
    #[must_use]
    pub fn moved(&self) -> Vec<(String, String)> {
        let all = self.walk().into_iter();
        all.filter_map(|(place, row)| Some((row.get(LIVE)?.as_str()?.to_owned(), self.path(&place))))
            .filter(|(was, now)| was != now)
            .collect()
    }

    // Finding.

    /// Everything in it that has an id, with its place, each before what is inside it.
    fn walk(&self) -> Vec<(String, &Values)> {
        fn list<'a>(rows: &'a Json, place: &str, found: &mut Vec<(String, &'a Values)>) {
            for row in rows.as_array().into_iter().flatten() {
                let (Some(id), Some(object)) = (row_id(row), row.as_object()) else {
                    continue;
                };
                let place = format!("{place}.#{id}");
                found.push((place.clone(), object));
                for inside in [FIELDS, LAYOUTS] {
                    if let Some(rows) = object.get(inside) {
                        list(rows, &format!("{place}.{inside}"), found);
                    }
                }
            }
        }
        let mut found = Vec::new();
        if let Some(rows) = self.0.get(FIELDS) {
            list(rows, FIELDS, &mut found);
        }
        found
    }

    /// The place of what somebody names by its id, or by the names on the way to it, such as `days.title`.
    fn find(&self, name: &str) -> Result<String> {
        let all = self.walk();
        let id = name.strip_prefix('#').unwrap_or(name);
        let by_id = all
            .iter()
            .find(|(_, row)| row.get(ROW_ID).and_then(Json::as_str) == Some(id));
        let by_name = || all.iter().find(|(place, _)| self.path(place) == name);
        let found = by_id.filter(|_| id.parse::<BlockId>().is_ok()).or_else(by_name);
        found.map(|(place, _)| place.clone()).ok_or_else(|| {
            Error::ReadAgain(format!(
                "there is no field `{}`. Somebody may have taken it away. Read the content type again",
                name.chars().take(80).collect::<String>()
            ))
        })
    }

    /// The names on the way to a place: `days.title`.
    fn path(&self, place: &str) -> String {
        let mut names = Vec::new();
        let mut here = String::new();
        for part in place.split('.') {
            if !here.is_empty() {
                here.push('.');
            }
            here.push_str(part);
            if part.starts_with('#') {
                let name = rows::at(&self.0, &here).and_then(|row| row["name"].as_str());
                names.push(name.unwrap_or_default());
            }
        }
        names.join(".")
    }

    /// What somebody names, with the names on the way to it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ReadAgain`] when it isn't there.
    pub fn get(&self, name: &str) -> Result<(String, &Values)> {
        let place = self.find(name)?;
        let row = rows::at(&self.0, &place).and_then(Json::as_object);
        Ok((self.path(&place), row.ok_or_else(|| rows::gone(name))?))
    }

    /// The names on the way to every field and kind of row, by its id.
    #[must_use]
    pub fn paths(&self) -> BTreeMap<String, String> {
        let all = self.walk().into_iter();
        all.filter_map(|(place, row)| Some((row.get(ROW_ID)?.as_str()?.to_owned(), self.path(&place))))
            .collect()
    }

    /// The list that each field and kind of row is in, by its id. From the top, so those of one list are in their order.
    pub fn lists(&self) -> Vec<(String, String)> {
        let all = self.walk().into_iter();
        all.filter_map(|(place, row)| {
            let id = row.get(ROW_ID)?.as_str()?.to_owned();
            Some((id, rows::split(&place).0.to_owned()))
        })
        .collect()
    }

    /// The ids of every field and kind of row, from the top.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.walk().into_iter().filter_map(|(_, row)| row.get(ROW_ID)?.as_str())
    }

    /// What is missing before it can be published, by the id of the field.
    #[must_use]
    pub fn lacks(&self) -> Vec<(String, Lack)> {
        let has = |row: &Values, key: &str| {
            row.get(key)
                .and_then(Json::as_array)
                .is_some_and(|list| !list.is_empty())
        };
        let mut found = Vec::new();
        for (place, row) in self.walk() {
            let id = rows::split(&place).1.trim_start_matches('#').to_owned();
            let label = row.get("label").and_then(Json::as_str).unwrap_or_default();
            if label.trim().is_empty() {
                found.push((id.clone(), Lack::Label));
            }
            let lack = match row.get("type").and_then(Json::as_str) {
                Some("group" | "repeater") if !has(row, FIELDS) => Lack::Fields,
                Some("flexible_content") if !has(row, LAYOUTS) => Lack::Kinds,
                Some("select") if !has(row, "choices") => Lack::Choices,
                None if !has(row, FIELDS) => Lack::Fields,
                _ => continue,
            };
            found.push((id, lack));
        }
        found
    }

    // Changing.

    /// Put something new in it. `field` is a definition, without a name if it follows the label. In flexible content it's a kind of
    /// row, which has no type. Gives its id.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it's wrong or can't be there, and [`Error::ReadAgain`] when that place is gone.
    pub fn add(&mut self, field: &Json, at: &At, beside: &Beside, rng: &impl Rng) -> Result<String> {
        let mut row = field.as_object().cloned().ok_or_else(|| {
            Error::Invalid("a new field must be an object with at least a `type` and a `label`".into())
        })?;
        row.retain(|key, _| !key.starts_with('_'));
        let mut row = Json::Object(row);
        let mut ids = rows::ids(&self.0);
        self.give_names(&mut row);
        give_ids(&mut row, &mut ids, rng)?;
        self.put(row, at, beside)
    }

    /// Put something back that was in it before, with its name and its ids. Nothing happens when it's there.
    ///
    /// # Errors
    ///
    /// As [`add`](Self::add).
    pub fn put_back(&mut self, row: Json, at: &At, beside: &Beside) -> Result<()> {
        let own = rows::ids(&[(FIELDS.to_owned(), json!([row]))].into_iter().collect());
        if !own.is_disjoint(&rows::ids(&self.0)) {
            return Ok(());
        }
        self.put(row, at, beside).map(drop)
    }

    /// Put a copy right after what it's of, or somewhere else. Its values are its own. Gives its id.
    ///
    /// # Errors
    ///
    /// As [`add`](Self::add).
    pub fn duplicate(&mut self, name: &str, at: Option<&At>, beside: &Beside, rng: &impl Rng) -> Result<String> {
        fn follow(row: &mut Json) {
            row[FOLLOWS] = true.into();
            row.as_object_mut().map(|row| row.remove(LIVE));
            for inside in [FIELDS, LAYOUTS] {
                let list = row.get_mut(inside).and_then(Json::as_array_mut);
                list.into_iter().flatten().for_each(follow);
            }
        }
        let place = self.find(name)?;
        let mut row = rows::at(&self.0, &place).cloned().ok_or_else(|| rows::gone(name))?;
        let mut ids = rows::ids(&self.0);
        follow(&mut row);
        give_ids(&mut row, &mut ids, rng)?;
        let after = At::After(name.to_owned());
        self.put(row, at.unwrap_or(&after), beside)
    }

    /// Put something somewhere else.
    ///
    /// # Errors
    ///
    /// As [`add`](Self::add).
    pub fn go(&mut self, name: &str, at: &At, beside: &Beside) -> Result<()> {
        let place = self.find(name)?;
        let to = self.place_for(at)?;
        let target = list_of(&to);
        if place == target || rows::is_inside(&target, &place) {
            return Err(Error::Invalid("a field can't be moved into itself".into()));
        }
        // It's there already.
        if let RowPlace::Before(other) | RowPlace::After(other) = &to
            && *other == place
        {
            return Ok(());
        }
        let row = rows::at(&self.0, &place).cloned().ok_or_else(|| rows::gone(name))?;
        let (from, _) = rows::split(&place);
        if from == target {
            rows::move_to(&mut self.0, &place, &to)?;
            return self.check();
        }
        rows::remove(&mut self.0, &place)?;
        self.insert(row, &to, beside)?;
        self.check()
    }

    /// Take something away, with everything in it. Gives it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ReadAgain`] when it isn't there.
    pub fn remove(&mut self, name: &str) -> Result<Json> {
        let place = self.find(name)?;
        let row = rows::remove(&mut self.0, &place)?;
        self.check()?;
        Ok(row)
    }

    /// Change settings of something. `null` takes one away. `seen` is what somebody saw of them, and gives what this writes over
    /// that they hadn't seen.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when a setting is wrong or can't change, and [`Error::ReadAgain`] when the field is gone.
    pub fn change(&mut self, name: &str, set: &Values, seen: Option<&Values>, beside: &Beside) -> Result<WrittenOver> {
        let place = self.find(name)?;
        let path = self.path(&place);
        let was = rows::at(&self.0, &place)
            .and_then(Json::as_object)
            .cloned()
            .ok_or_else(|| rows::gone(name))?;
        let is_live = live_at(&beside.live, &path).is_some();
        let mut row = was.clone();
        if let Some(key) = set
            .keys()
            .find(|key| key.starts_with('_') || [FIELDS, LAYOUTS].contains(&key.as_str()))
        {
            return Err(Error::Invalid(format!(
                "`{key}` isn't changed as a setting. Add, move, change and remove what is inside a field by itself"
            )));
        }
        if let Some(ty) = set.get("type").filter(|ty| was.get("type") != Some(*ty)) {
            if is_live {
                return Err(Error::Invalid(format!(
                    "`{path}` is live, and what it holds stays. Add another field for something else"
                )));
            }
            if !was.contains_key("type") || ty.is_null() {
                return Err(Error::Invalid(
                    "a kind of row has no `type`, and every field needs one".into(),
                ));
            }
            row.retain(|key, _| {
                key.starts_with('_') || ["name", "label", "help", "required", "show_when"].contains(&key.as_str())
            });
        }
        for (key, value) in set {
            if key == "choices" {
                continue;
            }
            if value.is_null() {
                row.remove(key);
            } else {
                row.insert(key.clone(), value.clone());
            }
        }
        if let Some(name) = set.get("name").and_then(Json::as_str)
            && was.get("name").and_then(Json::as_str) != Some(name)
        {
            if is_live {
                return Err(Error::Invalid(format!(
                    "`{path}` is live, and its values are stored under that name. Change its `label`, which is what people see"
                )));
            }
            validate_field_name(name).map_err(|_| {
                Error::Invalid(format!(
                    "`{name}` can't be a field's name: use lowercase letters, digits and underscores, starting with a letter"
                ))
            })?;
            let above = self.path(rows::split(rows::split(&place).0).0);
            if is_meant(&above, name, &Json::Object(was.clone()), beside) {
                return Err(Error::Invalid(format!(
                    "`{name}` is the name of a field that is or was here, and entries have its values. Choose another name, or bring \
                     that field back"
                )));
            }
            row.remove(FOLLOWS);
        }
        let mut renamed = BTreeMap::new();
        if let Some(choices) = set.get("choices") {
            let kept = live_at(&beside.live, &path).map(choices_of).unwrap_or_default();
            let following = was.get("choices").and_then(Json::as_array).into_iter().flatten();
            let following = following.filter(|one| one[FOLLOWS] == Json::Bool(true));
            let following = following
                .filter_map(|one| Some(one["value"].as_str()?.to_owned()))
                .collect();
            let (choices, others) = named_choices(choices, &kept, &following)?;
            renamed = others;
            row.insert("choices".into(), choices);
        }
        // A default that nobody mentioned, and that doesn't fit any more, such as a choice that is gone.
        if row.contains_key("default") && !set.contains_key("default") {
            let alone = |row: &Values| {
                let mut row = row.clone();
                row.remove("show_when");
                let form = Self([(FIELDS.to_owned(), json!([row]))].into_iter().collect());
                form.fields().is_ok()
            };
            let mut without = row.clone();
            without.remove("default");
            if !alone(&row) && alone(&without) {
                row = without;
            }
        }
        let list = rows::split(&place).0.to_owned();
        let old = was.get("name").and_then(Json::as_str).unwrap_or_default().to_owned();
        rows::set(&mut self.0, &place, Json::Object(row))?;
        if set.contains_key("label") {
            self.name_after_label(&place, beside)?;
        }
        let now = rows::at(&self.0, &place)
            .and_then(|row| row["name"].as_str())
            .unwrap_or_default()
            .to_owned();
        self.tell_conditions(&list, &old, &now, &renamed)?;
        self.check()?;
        let now = rows::at(&self.0, &place).cloned().unwrap_or_default();
        let over = seen.into_iter().flatten().filter_map(|(key, seen)| {
            let theirs = was.get(key).unwrap_or(&Json::Null);
            let is_over = set.contains_key(key) && theirs != seen && *theirs != now[key];
            is_over.then(|| (key.clone(), theirs.clone()))
        });
        Ok(over.collect())
    }

    /// Put `row` in, under a name that nothing beside it has.
    fn put(&mut self, row: Json, at: &At, beside: &Beside) -> Result<String> {
        let id = row_id(&row).unwrap_or_default().to_owned();
        let to = self.place_for(at)?;
        self.insert(row, &to, beside)?;
        self.check()?;
        Ok(id)
    }

    fn insert(&mut self, mut row: Json, to: &RowPlace, beside: &Beside) -> Result<()> {
        let list = list_of(to);
        let is_kind = rows::split(&list).1 == LAYOUTS;
        if is_kind == row.get("type").is_some() {
            return Err(Error::Invalid(if is_kind {
                "in flexible content, there are kinds of row: each has a `label` and `fields`, and no `type`. Put a field in one of \
                 them"
                    .into()
            } else {
                format!("a field needs a `type`: {}", TYPES.join(", "))
            }));
        }
        let names = self.names_in(&list, None);
        let above = self.path(rows::split(&list).0);
        let is_taken =
            |name: &str| names.contains(name) || is_meant(&above, name, &row, beside) || is_kept(&list, name, &row);
        let name = row["name"].as_str().unwrap_or_default();
        if is_taken(name) {
            let free = free_name(name, is_taken);
            row["name"] = free.into();
        }
        rows::insert(&mut self.0, row, to).map(drop)
    }

    /// Where something goes, as a place of rows.
    fn place_for(&self, at: &At) -> Result<RowPlace> {
        let inside = |name: &Option<String>| -> Result<String> {
            let Some(name) = name else { return Ok(FIELDS.into()) };
            let place = self.find(name)?;
            let ty = rows::at(&self.0, &place).and_then(|row| row.get("type")?.as_str());
            let list = match ty {
                None | Some("group" | "repeater") => FIELDS,
                Some("flexible_content") => LAYOUTS,
                Some(ty) => {
                    return Err(Error::Invalid(format!(
                        "nothing can be put in `{name}`, which is a {ty}"
                    )));
                }
            };
            Ok(format!("{place}.{list}"))
        };
        Ok(match at {
            At::Before(name) => RowPlace::Before(self.find(name)?),
            At::After(name) => RowPlace::After(self.find(name)?),
            At::StartOf(name) => RowPlace::StartOf(inside(name)?),
            At::EndOf(name) => RowPlace::EndOf(inside(name)?),
        })
    }

    fn names_in(&self, list: &str, but: Option<&str>) -> BTreeSet<String> {
        let rows = rows::at(&self.0, list).and_then(Json::as_array).into_iter().flatten();
        rows.filter(|row| row_id(row) != but || but.is_none())
            .filter_map(|row| Some(row["name"].as_str()?.to_owned()))
            .collect()
    }

    /// Names for what has none, in `row` and inside it, each from its label.
    fn give_names(&self, row: &mut Json) {
        if row["name"].as_str().is_none_or(str::is_empty) {
            let label = row["label"].as_str().unwrap_or_default();
            let name = name_from(label).unwrap_or_else(|| row["type"].as_str().unwrap_or("kind").to_owned());
            row["name"] = name.into();
            row[FOLLOWS] = true.into();
        }
        if row["label"].is_null() {
            row["label"] = row["name"].clone();
        }
        if let Some(choices) = row.get("choices")
            && let Ok((choices, _)) = named_choices(choices, &BTreeSet::new(), &BTreeSet::new())
        {
            row["choices"] = choices;
        }
        let is_kind = row.get("type").is_none();
        for inside in [FIELDS, LAYOUTS] {
            let Some(list) = row.get_mut(inside).and_then(Json::as_array_mut) else {
                continue;
            };
            let mut names = BTreeSet::new();
            for one in list.iter_mut().filter(|one| one.is_object()) {
                self.give_names(one);
                let name = one["name"].as_str().unwrap_or_default().to_owned();
                let is_taken = |name: &str| names.contains(name) || (is_kind && name == LAYOUT);
                // Two that somebody gave the same name are told so. Two labels can be the same.
                let name = if one[FOLLOWS] == Json::Bool(true) {
                    free_name(&name, is_taken)
                } else {
                    name
                };
                one["name"] = name.clone().into();
                names.insert(name);
            }
        }
    }

    /// Give a field that follows its label a name after it, unless it's live.
    fn name_after_label(&mut self, place: &str, beside: &Beside) -> Result<()> {
        let Some(row) = rows::at(&self.0, place).cloned() else {
            return Ok(());
        };
        if row[FOLLOWS] != Json::Bool(true) || live_at(&beside.live, &self.path(place)).is_some() {
            return Ok(());
        }
        let Some(name) = name_from(row["label"].as_str().unwrap_or_default()) else {
            return Ok(());
        };
        let list = rows::split(place).0.to_owned();
        let names = self.names_in(&list, row_id(&row));
        let above = self.path(rows::split(&list).0);
        let is_taken =
            |name: &str| names.contains(name) || is_meant(&above, name, &row, beside) || is_kept(&list, name, &row);
        rows::set(&mut self.0, &format!("{place}.name"), free_name(&name, is_taken).into())
    }

    /// What is shown for some answers of the field called `old` in `list` knows its new name, and what its choices are called now.
    fn tell_conditions(&mut self, list: &str, old: &str, new: &str, renamed: &BTreeMap<String, String>) -> Result<()> {
        if old == new && renamed.is_empty() {
            return Ok(());
        }
        let ids: Vec<String> = rows::at(&self.0, list)
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter(|row| row["show_when"]["field"] == *old)
            .filter_map(|row| row_id(row).map(str::to_owned))
            .collect();
        for id in ids {
            let place = format!("{list}.#{id}.show_when");
            let Some(mut when) = rows::at(&self.0, &place).cloned() else {
                continue;
            };
            when["field"] = new.into();
            for value in when["is"].as_array_mut().into_iter().flatten() {
                if let Some(new) = value.as_str().and_then(|value| renamed.get(value)) {
                    *value = new.clone().into();
                }
            }
            rows::set(&mut self.0, &place, when)?;
        }
        Ok(())
    }

    /// Take away conditions about something that isn't there any more, and see that the rest is right.
    fn check(&mut self) -> Result<()> {
        let mut lists = vec![FIELDS.to_owned()];
        let places: Vec<(String, &Values)> = self.walk();
        if places.iter().filter(|(_, row)| row.contains_key("type")).count() > MAX_FIELDS {
            return Err(Error::Invalid(format!(
                "a content type has at most {MAX_FIELDS} fields"
            )));
        }
        // A kind of row and the flexible content that it's in are one level.
        let depth = |place: &str| place.split('.').filter(|part| *part == FIELDS).count();
        if places.iter().any(|(place, _)| depth(place) > MAX_DEPTH) {
            return Err(Error::Invalid(format!("fields can be at most {MAX_DEPTH} levels deep")));
        }
        for (place, row) in &places {
            if row.contains_key(FIELDS) {
                lists.push(format!("{place}.{FIELDS}"));
            }
        }
        for list in lists {
            let rows = rows::at(&self.0, &list)
                .and_then(Json::as_array)
                .cloned()
                .unwrap_or_default();
            for row in &rows {
                let Some(when) = row.get("show_when") else { continue };
                let other = rows
                    .iter()
                    .find(|other| other["name"] == when["field"] && !std::ptr::eq(*other, row));
                let is = when["is"].as_array().cloned().unwrap_or_default();
                let can_be = |value: &Json| match other.and_then(|other| other["type"].as_str()) {
                    Some("select") => {
                        let choices = other.and_then(|other| other["choices"].as_array());
                        choices
                            .into_iter()
                            .flatten()
                            .any(|choice| choice["value"] == *value || choice == value)
                    }
                    Some("true_false") => value.is_boolean(),
                    Some("text") => value.is_string(),
                    Some("number") => value.is_number(),
                    _ => false,
                };
                let left: Vec<Json> = is.iter().filter(|value| can_be(value)).cloned().collect();
                if left.len() == is.len() && !left.is_empty() {
                    continue;
                }
                let place = format!("{list}.#{}.show_when", row_id(row).unwrap_or_default());
                let when = if left.is_empty() {
                    Json::Null
                } else {
                    json!({ "field": when["field"], "is": left })
                };
                rows::set(&mut self.0, &place, when)?;
            }
        }
        self.fields().map(drop)
    }
}

/// The published field at these names, as [`Form::path`] has them.
#[must_use]
pub fn live_at<'a>(live: &'a Fields, path: &str) -> Option<&'a Field> {
    fn find<'a>(fields: &'a [Field], names: &[&str]) -> Option<&'a Field> {
        let [name, rest @ ..] = names else { return None };
        let field = fields.iter().find(|field| field.name == *name)?;
        match (rest, &field.ty) {
            ([], _) => Some(field),
            (_, FieldType::Group(fields) | FieldType::Repeater { fields, .. }) => find(fields, rest),
            // A kind of row by itself says that the field it's in is live.
            ([kind], FieldType::FlexibleContent { layouts, .. }) => {
                layouts.iter().any(|layout| layout.name == *kind).then_some(field)
            }
            ([kind, rest @ ..], FieldType::FlexibleContent { layouts, .. }) => {
                find(&layouts.iter().find(|layout| layout.name == *kind)?.fields, rest)
            }
            _ => None,
        }
    }
    find(&live.0, &path.split('.').collect::<Vec<_>>())
}

fn choices_of(field: &Field) -> BTreeSet<String> {
    match &field.ty {
        FieldType::Select { choices, .. } => choices.iter().map(|choice| choice.value.clone()).collect(),
        _ => BTreeSet::new(),
    }
}

/// The list that a place is in.
fn list_of(to: &RowPlace) -> String {
    match to {
        RowPlace::Before(row) | RowPlace::After(row) => rows::split(row).0.to_owned(),
        RowPlace::StartOf(list) | RowPlace::EndOf(list) => list.clone(),
    }
}

/// Whether a name in what is called `above` means something else already, so that `row` can't get it. Its own it can.
fn is_meant(above: &str, name: &str, row: &Json, beside: &Beside) -> bool {
    let path = if above.is_empty() {
        name.to_owned()
    } else {
        format!("{above}.{name}")
    };
    row[LIVE] != *path && beside.taken.contains(&path)
}

/// Whether a name means something already in a list, whatever is in it.
fn is_kept(list: &str, name: &str, row: &Json) -> bool {
    let is_top = list == FIELDS;
    (is_top && name == CONTENT)
        // The picture that stands for the entry is a picture.
        || (is_top && name == MAIN_PICTURE && row["type"] != "image")
        || name == LAYOUT
}

/// New ids for a row and everything in it.
fn give_ids(row: &mut Json, taken: &mut BTreeSet<BlockId>, rng: &impl Rng) -> Result<()> {
    let id = std::iter::repeat_with(|| BlockId::generate(rng))
        .find(|id| id.as_ref().is_ok_and(|id| !taken.contains(id)) || id.is_err())
        .ok_or(Error::NotFound)??;
    taken.insert(id);
    row[ROW_ID] = id.as_str().into();
    for inside in [FIELDS, LAYOUTS] {
        for one in row.get_mut(inside).and_then(Json::as_array_mut).into_iter().flatten() {
            if one.is_object() {
                give_ids(one, taken, rng)?;
            }
        }
    }
    Ok(())
}

/// The choices as they are stored, and the other values that some of them got. One whose value is `kept`, because entries have it,
/// keeps it whatever it's called now. Those that came without one, and those `following`, have one after their label.
fn named_choices(
    choices: &Json,
    kept: &BTreeSet<String>,
    following: &BTreeSet<String>,
) -> Result<(Json, BTreeMap<String, String>)> {
    let wrong = || Error::Invalid("`choices` must be a list, each like {\"label\": \"Red\"} or \"Red\"".into());
    let list = choices.as_array().ok_or_else(wrong)?;
    // Also one that isn't there any more is never something else, because entries have it.
    let mut taken = kept.clone();
    let mut renamed = BTreeMap::new();
    let mut made = Vec::with_capacity(list.len());
    for one in list {
        let value = one["value"].as_str().unwrap_or_default();
        let label = one.as_str().or_else(|| one["label"].as_str()).unwrap_or(value).trim();
        if label.is_empty() {
            continue;
        }
        // Somebody who writes both means both.
        let follows = value.is_empty() || following.contains(value);
        let new = if kept.contains(value) || !follows {
            value.to_owned()
        } else {
            free_name(&name_from(label).unwrap_or_else(|| "choice".into()), |name| {
                taken.contains(name)
            })
        };
        if !value.is_empty() && new != value {
            renamed.insert(value.to_owned(), new.clone());
        }
        taken.insert(new.clone());
        let mut choice = json!({ "value": new, "label": label });
        if follows && !kept.contains(value) {
            choice[FOLLOWS] = true.into();
        }
        made.push(choice);
    }
    Ok((made.into(), renamed))
}

/// The first of `name`, `name_2`, `name_3` and so on that isn't taken.
fn free_name(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut free = name.to_owned();
    let mut count = 1;
    while is_taken(&free) {
        count += 1;
        free = format!("{name}_{count}");
    }
    free
}

/// A name for code from what people call something: `Phone number` is `phone_number`. `None` when no letter of it can be in one.
#[must_use]
pub fn name_from(label: &str) -> Option<String> {
    let mut name = String::new();
    for letter in label.chars().flat_map(char::to_lowercase) {
        let plain = match letter {
            'a'..='z' | '0'..='9' => {
                name.push(letter);
                continue;
            }
            'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'č' => "c",
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'ì'..='ï' | 'ī' | 'į' => "i",
            'ð' | 'đ' | 'ď' => "d",
            'ñ' | 'ń' | 'ň' => "n",
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => "o",
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => "u",
            'ý' | 'ÿ' => "y",
            'ß' => "ss",
            'þ' => "th",
            'ł' => "l",
            'ř' => "r",
            'ś' | 'š' => "s",
            'ť' => "t",
            'ź' | 'ż' | 'ž' => "z",
            // An accent that is written after its letter, or an apostrophe in a word.
            '\u{300}'..='\u{36f}' | '\'' | '’' => "",
            _ if name.ends_with('_') || name.is_empty() => "",
            _ => "_",
        };
        name.push_str(plain);
    }
    let name = name.trim_start_matches(|letter: char| !letter.is_ascii_lowercase());
    let name: String = name.chars().take(LONGEST_NAME).collect();
    let name = name.trim_end_matches('_');
    (!name.is_empty()).then(|| name.to_owned())
}

/// Whether an entry has something at these names, in any row.
#[must_use]
pub fn has_value(values: &Values, names: &[&str]) -> bool {
    fn is_there(value: &Json, names: &[&str]) -> bool {
        match (names, value) {
            (_, Json::Null) => false,
            ([], Json::Object(object)) => rich_text::is_one(object) || !object.is_empty(),
            ([], Json::Array(list)) => !list.is_empty(),
            ([], _) => true,
            (_, Json::Array(rows)) => rows.iter().any(|row| match row.get(LAYOUT).and_then(Json::as_str) {
                Some(layout) => names[0] == layout && is_there(row, &names[1..]),
                None => is_there(row, names),
            }),
            ([name, rest @ ..], Json::Object(object)) => object.get(*name).is_some_and(|value| is_there(value, rest)),
            _ => false,
        }
    }
    let [name, rest @ ..] = names else { return false };
    values.get(*name).is_some_and(|value| is_there(value, rest))
}
