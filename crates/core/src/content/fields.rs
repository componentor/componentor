//! Field values on their way to storage: checked against the field groups of the site, with the index of
//! what they point at (record 0002, decisions 4 and 7).

use serde_json::{Map, Value as Json};

use super::{field_group, relation, template};
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::schema::{Field, FieldType, Fields, LAYOUT, Location, MAX_PROBLEMS, Moment, Pointer, Problem, rich_text};
use crate::{ChangeSetBuilder, Error, Guard, Id, Result};

pub use crate::schema::{CONTENT, MAIN_PICTURE, SEARCH_DESCRIPTION, SEARCH_HIDDEN, SEARCH_PICTURE, SEARCH_TITLE};

/// What the values of an entry were, and what happens to it.
pub(super) struct Values<'a> {
    /// The values that count as known. They aren't checked again.
    pub was: &'a Map<String, Json>,
    pub moment: Moment,
}

/// The fields of the entries at `location`.
///
/// # Errors
///
/// Returns an error when storage fails or a stored field group isn't valid.
pub async fn of<S: Storage>(storage: &S, location: &Location) -> Result<Fields> {
    let groups = field_group::all_records(storage).await?;
    fields_in(&groups, location)
}

/// The fields at each of these locations, with one question to the storage.
///
/// # Errors
///
/// Returns an error when storage fails or a stored field group isn't valid.
pub async fn of_each<S: Storage>(storage: &S, locations: &[Location]) -> Result<Vec<Fields>> {
    let groups = field_group::all_records(storage).await?;
    locations.iter().map(|location| fields_in(&groups, location)).collect()
}

/// The same, for writing the entry `id`. The changeset may only be written while every field group is as
/// it was read.
pub(super) async fn load<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    location: &Location,
    id: Id,
) -> Result<Fields> {
    let groups = field_group::all_records(storage).await?;
    let fields = fields_in(&groups, location)?;
    let kind = match location {
        Location::PostType(_) => Kind::Post,
        Location::Taxonomy(_) => Kind::Term,
        Location::Users => Kind::User,
    };
    builder.require(Guard::still(Query::new(Kind::FieldGroup), &groups, conflict(kind, id)))?;
    Ok(fields)
}

fn fields_in(groups: &[Record], location: &Location) -> Result<Fields> {
    let mut fields = Fields::default();
    for record in groups {
        // Most groups are for something else, so their definitions aren't read.
        let locations = record.at("locations").unwrap_or_default();
        if field_group::read_locations(&locations).contains(location) {
            fields.0.extend(field_group::FieldGroup::from_record(record)?.fields);
        }
    }
    if matches!(location, Location::PostType(_)) {
        // Whatever a definition from before pages says, the main content is one (record 0006, decision 7).
        match fields.0.iter_mut().find(|field| field.name == CONTENT) {
            Some(content) => content.ty = FieldType::Page,
            None => fields.0.push(Field::new(CONTENT, FieldType::Page)),
        }
        if *location == Location::PostType(template::TYPE.into()) {
            // Whatever a field group says, these are ours.
            fields.0.retain(|field| field.name == CONTENT);
            fields.0.extend(template::fields());
        }
        if ["post", "page"]
            .map(|ty| Location::PostType(ty.into()))
            .contains(location)
            && fields.get(MAIN_PICTURE).is_none()
        {
            fields.0.push(Field::new(MAIN_PICTURE, FieldType::Image));
        }
        // A template has no page of its own.
        let has_page = *location != Location::PostType(template::TYPE.into());
        for field in for_search_engines() {
            // One that the site has itself, with this name, stays what it is.
            if has_page && fields.get(&field.name).is_none() {
                fields.0.push(field);
            }
        }
    }
    Ok(fields)
}

/// Whether a field is one that this program gives a type by itself, and that nobody has defined in another way.
pub fn is_given(field: &Field) -> bool {
    field.ty == FieldType::Page
        || *field == Field::new(MAIN_PICTURE, FieldType::Image)
        || for_search_engines().contains(field)
}

/// What every entry with a page of its own can say to search engines (record 0016).
fn for_search_engines() -> [Field; 4] {
    let text = |multiline, most| FieldType::Text {
        multiline,
        max_length: Some(most),
    };
    [
        (
            SEARCH_TITLE,
            text(false, 200),
            "The title in search engines and shared links. Empty: the title.",
        ),
        (
            SEARCH_DESCRIPTION,
            text(true, 500),
            "What it says there. Empty: how the text begins.",
        ),
        (
            SEARCH_PICTURE,
            FieldType::Image,
            "The picture of shared links. Empty: the main picture.",
        ),
        (
            SEARCH_HIDDEN,
            FieldType::TrueFalse,
            "Ask search engines to leave it out.",
        ),
    ]
    .map(|(name, ty, help)| Field {
        help: help.into(),
        ..Field::new(name, ty)
    })
}

/// Insert `record` with its field values checked, and return it as it will be stored.
pub(super) async fn insert<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    schema: &Fields,
    location: &Location,
    values: &Values<'_>,
    record: Record,
) -> Result<Record> {
    let record = check(storage, builder, schema, location, values, record).await?;
    builder.fields_are_checked(record.kind, record.id);
    builder.insert(record.clone())?;
    relation::index(storage, builder, schema, None, &record).await?;
    Ok(record)
}

/// Save `after` over `before` with its field values checked, and return it as it will be stored.
pub(super) async fn update<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    schema: &Fields,
    location: &Location,
    values: &Values<'_>,
    before: &Record,
    after: Record,
) -> Result<Record> {
    let after = check(storage, builder, schema, location, values, after).await?;
    builder.fields_are_checked(after.kind, after.id);
    builder.update(before, after.clone())?;
    relation::index(storage, builder, schema, Some(before), &after).await?;
    Ok(after)
}

async fn check<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    schema: &Fields,
    location: &Location,
    values: &Values<'_>,
    record: Record,
) -> Result<Record> {
    let empty = Map::new();
    let now = record.fields().unwrap_or(&empty);
    let checked = schema.check(values.was, now, &location.to_string(), values.moment)?;
    check_targets(
        storage,
        builder,
        &checked.new_pointers,
        conflict(record.kind, record.id),
    )
    .await?;
    Ok(record.with(FIELDS, Scalar::Json(Json::Object(checked.values))))
}

/// Check the values of a draft of the post `id`, whatever is still missing. `was` holds the ones that count as
/// known. Returns the fields of the post, and the values in the form to store.
pub(super) async fn check_draft<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    location: &Location,
    id: Id,
    was: &Map<String, Json>,
    now: &Map<String, Json>,
) -> Result<(Fields, Map<String, Json>)> {
    let schema = load(storage, builder, location, id).await?;
    let moment = Moment {
        new: false,
        complete: false,
        was_complete: false,
    };
    let checked = schema.check(was, now, &location.to_string(), moment)?;
    check_targets(storage, builder, &checked.new_pointers, conflict(Kind::Draft, id)).await?;
    builder.fields_are_checked(Kind::Draft, id);
    Ok((schema, checked.values))
}

/// The value at a place, if the field that it's in [may be sent](that_may_be_sent).
#[must_use]
pub fn sent(schema: &Fields, place: &str, value: Json) -> Option<Json> {
    let name = crate::schema::rows::field_of(place);
    let one = [(name.to_owned(), value)].into_iter().collect();
    that_may_be_sent(schema, &one).0.remove(name)
}

/// The values that may leave the site, and the names of the others: those whose field is gone, or is from a newer version, so
/// that nobody knows what they are.
///
/// A text with formatting that was stored before those were cleaned comes as it would be stored now.
#[must_use]
pub fn that_may_be_sent(schema: &Fields, values: &Map<String, Json>) -> (Map<String, Json>, Vec<String>) {
    fn is_known(field: &Field) -> bool {
        match &field.ty {
            FieldType::Newer(_) => false,
            FieldType::Group(fields) | FieldType::Repeater { fields, .. } => fields.iter().all(is_known),
            FieldType::FlexibleContent { layouts, .. } => {
                layouts.iter().all(|layout| layout.fields.iter().all(is_known))
            }
            _ => true,
        }
    }
    let mut kept = Vec::new();
    let mut sent = values.clone();
    sent.retain(|name, value| {
        let field = schema.get(name).filter(|field| is_known(field));
        match field {
            Some(field) => clean(field, value),
            None => kept.push(name.clone()),
        }
        field.is_some()
    });
    (sent, kept)
}

/// Clean the texts with formatting in a value that were stored as somebody wrote them.
fn clean(field: &Field, value: &mut Json) {
    fn all(fields: &[Field], values: &mut Json) {
        for field in fields {
            if let Some(value) = values.get_mut(&field.name) {
                clean(field, value);
            }
        }
    }
    match (&field.ty, value) {
        (FieldType::RichText, value @ Json::String(_)) => {
            let text = rich_text::read(value, None);
            *value = text.ok().flatten().unwrap_or_default();
        }
        (FieldType::Group(fields), value) => all(fields, value),
        (FieldType::Repeater { fields, .. }, Json::Array(rows)) => rows.iter_mut().for_each(|row| all(fields, row)),
        (FieldType::FlexibleContent { layouts, .. }, Json::Array(rows)) => {
            for row in rows {
                let name = row.get(LAYOUT).and_then(Json::as_str);
                if let Some(layout) = layouts.iter().find(|layout| Some(layout.name.as_str()) == name) {
                    all(&layout.fields, row);
                }
            }
        }
        _ => {}
    }
}

/// Everything that is newly pointed at must exist, and be of the right post type or taxonomy.
///
/// An entry can still be deleted at the same moment, just as it can be deleted later. A field then points at
/// something that is gone, which [`relation::pointing_at`] finds, and so can an icon. A picture can't: `builder` may only write while it's
/// there, or fails with `refused`. One in the trash is there, and leaves an empty place until it's restored.
async fn check_targets<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    pointers: &[Pointer],
    refused: Error,
) -> Result<()> {
    let mut problems = Vec::new();
    for (kind, home) in [
        (Kind::Post, Some("type")),
        (Kind::Term, Some("taxonomy")),
        (Kind::User, None),
        (Kind::Media, None),
        (Kind::Icon, None),
    ] {
        let pointers: Vec<_> = pointers.iter().filter(|pointer| pointer.to == kind).collect();
        let found = super::all_with_ids(storage, kind, pointers.iter().map(|pointer| pointer.id)).await?;
        for pointer in pointers {
            if problems.len() == MAX_PROBLEMS {
                break;
            }
            let message = match found.iter().find(|record| record.id == pointer.id) {
                // One that is deleted leaves the words beside it, so it stops nobody from saving, publishing or bringing back
                // what they had. One that never was is a mistake.
                None if kind == Kind::Icon => {
                    if !storage.history(kind, pointer.id).await?.is_empty() {
                        continue;
                    }
                    format!("has the icon {}, which doesn't exist", pointer.id)
                }
                None if kind == Kind::Media => format!("has the picture {}, which doesn't exist", pointer.id),
                None => format!("points at the {kind} {}, which doesn't exist", pointer.id),
                Some(record) => {
                    let home = home.and_then(|column| record.get(column));
                    let Some(Scalar::Text(home)) = home else {
                        continue;
                    };
                    if pointer.only.is_empty() || pointer.only.contains(home) {
                        continue;
                    }
                    format!(
                        "points at a {kind} of `{home}`, and it takes only `{}`",
                        pointer.only.join("`, `")
                    )
                }
            };
            problems.push(Problem {
                field: pointer.place.clone(),
                label: pointer.label.clone(),
                message,
            });
        }
        if kind == Kind::Media && !found.is_empty() {
            let ids: Vec<Id> = found.iter().map(|record| record.id).collect();
            for ids in ids.chunks(MAX_LIMIT as usize) {
                let query = Query::new(kind).filter(Filter::In {
                    target: Target::Column("id".into()),
                    values: ids.iter().copied().map(Scalar::Id).collect(),
                });
                builder.require(Guard::new(query, ids.to_vec(), refused.clone()))?;
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::Fields(problems))
    }
}
