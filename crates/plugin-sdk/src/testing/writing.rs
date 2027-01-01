//! The fields of entries in the stand-in: enough of what the site does with rows and pictures that a plugin sees the same.

use serde_json::{Map, Value, json};

type Fields = Map<String, Value>;

/// The definition of a field in `plugin.json`, if it's there.
fn field<'a>(fields: &'a Value, name: &str) -> Option<&'a Value> {
    fields.as_array()?.iter().find(|field| field["name"] == name)
}

/// A value as the site keeps it. Nothing is taken as `None`.
fn kept(field: Option<&Value>, value: &Value, new_id: &mut impl FnMut() -> String) -> Option<Value> {
    if value.is_null() || value.as_array().is_some_and(Vec::is_empty) {
        return None;
    }
    let picture = |value: &Value| {
        if value.is_string() {
            json!({ "picture": value })
        } else {
            value.clone()
        }
    };
    let mut row = |value: Value, fields: Option<&Value>| {
        let mut row = value.as_object().cloned().unwrap_or_default();
        if let Some(fields) = fields {
            row = tidy(fields, &row, new_id);
        }
        row.entry("_id").or_insert_with(|| new_id().into());
        Value::Object(row)
    };
    let rows = value.as_array().into_iter().flatten();
    Some(match field.and_then(|field| field["type"].as_str()) {
        Some("image") => picture(value),
        Some("gallery") => rows.map(|value| row(picture(value), None)).collect(),
        Some("repeater") => rows
            .map(|value| row(value.clone(), field.map(|field| &field["fields"])))
            .collect(),
        _ => value.clone(),
    })
}

/// The values of a new entry, or of a row.
pub fn tidy(fields: &Value, values: &Fields, new_id: &mut impl FnMut() -> String) -> Fields {
    let one = |(name, value): (&String, &Value)| Some((name.clone(), kept(field(fields, name), value, new_id)?));
    values.iter().filter_map(one).collect()
}

/// Rows of a field, and the place of one of them: `variations.#abc` is the row `abc` in `variations`.
fn row<'a>(values: &'a mut Fields, name: &str) -> Result<(&'a mut Vec<Value>, usize), String> {
    let nothing = || format!("there is no row `{name}`");
    let (list, id) = name.split_once(".#").ok_or_else(nothing)?;
    let rows = values.get_mut(list).and_then(Value::as_array_mut).ok_or_else(nothing)?;
    let place = rows.iter().position(|row| row["_id"] == id).ok_or_else(nothing)?;
    Ok((rows, place))
}

/// One of the edits of fields and rows.
pub fn edit(
    fields: &Value,
    values: &mut Fields,
    edit: &Value,
    new_id: &mut impl FnMut() -> String,
) -> Result<(), String> {
    let text = |name: &str| edit[name].as_str().unwrap_or_default();
    match text("do") {
        "set_field" => {
            let name = text("field");
            let (values, fields, name) = match name.rsplit_once('.') {
                Some((of, name)) if of.contains(".#") => {
                    let (rows, place) = row(values, of)?;
                    let list = of.split('.').next().unwrap_or_default();
                    let inside = field(fields, list).map_or(&Value::Null, |field| &field["fields"]);
                    let row = rows[place].as_object_mut().ok_or("a row is an object")?;
                    (row, inside, name)
                }
                _ => (values, fields, name),
            };
            match kept(field(fields, name), &edit["value"], new_id) {
                Some(value) => drop(values.insert(name.to_owned(), value)),
                None => drop(values.remove(name)),
            }
        }
        "add_row" => {
            let list = edit["at"]["end_of"].as_str();
            let list = list.ok_or("the stand-in adds rows at the end, with `end_of`")?;
            let new = kept(field(fields, list), &json!([edit["row"]]), new_id);
            let rows = values.entry(list).or_insert_with(|| json!([]));
            let rows = rows.as_array_mut().ok_or("the field has no rows")?;
            rows.extend(new.iter().filter_map(Value::as_array).flatten().cloned());
        }
        "remove_row" => {
            let (rows, place) = row(values, text("row"))?;
            rows.remove(place);
        }
        _ => return Err(format!("the stand-in doesn't know the edit {edit}")),
    }
    Ok(())
}
