//! Which fields are the same in every language is part of a field's definition now, not a setting of the post
//! type (record 0004, "As built").
//!
//! Fields had no definitions before, so each one in the setting gets one, in a field group of the post type.
//! Its type is worked out from the values that posts have. Values never change here: one that doesn't fit is
//! kept until someone changes it. Every copy of a site runs this by itself, so the ids and times are the same
//! on all of them.
use std::collections::BTreeSet;

use componentor_migrations::Step;
use laravel::db::{Connection, Values, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::{Map, Value as Json, json};

const SETTING: &str = "same_in_every_language";

pub fn change(step: &mut Step) {
    step.write(to_definitions, to_settings);
}

struct PostType {
    id: Uuid,
    name: String,
    settings: Map<String, Json>,
}

struct Group {
    id: Uuid,
    locations: Vec<Json>,
    definitions: Vec<Json>,
}

async fn post_types(db: &Connection) -> laravel::Result<Vec<PostType>> {
    let rows = db.table("post_types").order_by("id").into_query().select().await?;
    let mut found = Vec::new();
    for row in rows {
        // Settings that aren't an object can't hold any.
        if let Json::Object(settings) = row.try_get("settings")? {
            found.push(PostType {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                settings,
            });
        }
    }
    Ok(found)
}

async fn groups(db: &Connection) -> laravel::Result<Vec<Group>> {
    let rows = db.table("field_groups").order_by("id").into_query().select().await?;
    let mut found = Vec::new();
    for row in rows {
        let (locations, definitions): (Json, Json) = (row.try_get("locations")?, row.try_get("definitions")?);
        if let (Json::Array(locations), Json::Array(definitions)) = (locations, definitions) {
            found.push(Group {
                id: row.try_get("id")?,
                locations,
                definitions,
            });
        }
    }
    Ok(found)
}

fn place(post_type: &str) -> Json {
    json!({ "post_type": post_type })
}

fn is_shared(definition: &Json) -> bool {
    definition[SETTING] == json!(true)
}

async fn save(db: &Connection, group: &Group) -> laravel::Result<()> {
    let values = Values::new()
        .set("locations", Json::Array(group.locations.clone()))
        .set("definitions", Json::Array(group.definitions.clone()));
    db.table("field_groups")
        .filter(col("id").eq(group.id))
        .update(values)
        .await?;
    Ok(())
}

async fn save_settings(db: &Connection, post_type: PostType) -> laravel::Result<()> {
    let values = Values::new().set("settings", Json::Object(post_type.settings));
    db.table("post_types")
        .filter(col("id").eq(post_type.id))
        .update(values)
        .await?;
    Ok(())
}

async fn to_definitions(db: &Connection) -> laravel::Result<()> {
    let mut groups = groups(db).await?;
    let mut settings = Vec::new();
    for mut post_type in post_types(db).await? {
        let had_setting = post_type.settings.contains_key(SETTING);
        let names: Vec<String> = match post_type.settings.shift_remove(SETTING) {
            Some(Json::Array(names)) => names
                .iter()
                .filter_map(Json::as_str)
                .filter(|name| is_field_name(name))
                .map(str::to_owned)
                .collect(),
            Some(other) => {
                // Not what the core wrote, so it isn't ours to change.
                post_type.settings.insert(SETTING.into(), other);
                continue;
            }
            None => Vec::new(),
        };
        settings.push((post_type, names, had_setting));
    }

    // Groups that are back after a visit to the older version, which only knows the setting.
    for group in &mut groups {
        let mut shared = BTreeSet::new();
        let mut only_post_types = true;
        for location in &group.locations {
            match settings
                .iter()
                .find(|(post_type, ..)| place(&post_type.name) == *location)
            {
                Some((_, names, _)) => shared.extend(names.iter().map(String::as_str)),
                None => only_post_types = false,
            }
        }
        let before = group.definitions.clone();
        for definition in group.definitions.iter_mut().filter_map(Json::as_object_mut) {
            let name = definition.get("name").and_then(Json::as_str).unwrap_or_default();
            if shared.contains(name) {
                definition.insert(SETTING.into(), true.into());
            } else if only_post_types {
                definition.shift_remove(SETTING);
            }
        }
        if group.definitions != before {
            save(db, group).await?;
        }
    }

    for (post_type, names, had_setting) in settings {
        let place = place(&post_type.name);
        let is_defined = |name: &String| {
            let mut here = groups.iter().filter(|group| group.locations.contains(&place));
            here.any(|group| group.definitions.iter().any(|definition| definition["name"] == **name))
        };
        let mut missing: Vec<String> = Vec::new();
        for name in names {
            if !is_defined(&name) && !missing.contains(&name) {
                missing.push(name);
            }
        }
        if !missing.is_empty() {
            let mut definitions = Vec::new();
            for name in &missing {
                let mut definition = guess(db, &post_type.name, name).await?;
                definition["name"] = json!(name);
                definition["label"] = json!(name);
                definition[SETTING] = json!(true);
                definitions.push(definition);
            }
            match groups.iter_mut().find(|group| group.id == post_type.id) {
                Some(group) => {
                    if !group.locations.contains(&place) {
                        group.locations.push(place);
                    }
                    group.definitions.extend(definitions);
                    save(db, group).await?;
                }
                None => create(db, &post_type, definitions).await?,
            }
        }
        if had_setting {
            save_settings(db, post_type).await?;
        }
    }
    Ok(())
}

async fn create(db: &Connection, post_type: &PostType, definitions: Vec<Json>) -> laravel::Result<()> {
    // 2026-12-22 00:00 UTC.
    let at = Timestamp::from_second(1_797_897_600)?;
    let fits = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_');
    let name = if post_type.name.bytes().all(fits) {
        post_type.name.clone()
    } else {
        post_type.id.simple().to_string()
    };
    let group = Values::new()
        // As unique as any, and the same on every copy of the site.
        .set("id", post_type.id)
        .set("version", 1_i64)
        .set("clocks", json!({}))
        .set("created_at", at)
        .set("updated_at", at)
        .set("name", format!("same-in-every-language-{name}"))
        .set("title", "Same in every language")
        .set("locations", json!([place(&post_type.name)]))
        .set("definitions", Json::Array(definitions))
        .set("source", "core")
        .set("schema_version", 1_i64)
        .set("sync_hash", None::<String>);
    db.table("field_groups").insert(group).await?;
    Ok(())
}

/// The type that fits the values posts have for the field. Text, when they differ or there are none.
async fn guess(db: &Connection, post_type: &str, name: &str) -> laravel::Result<Json> {
    if name == "content" {
        return Ok(json!({ "type": "rich_text" }));
    }
    const PAGE: usize = 500;
    let (mut numbers, mut bools, mut others, mut lines) = (false, false, false, false);
    let mut after: Option<Uuid> = None;
    loop {
        let mut posts = db.table("posts").filter(col("type").eq(post_type));
        if let Some(after) = after {
            posts = posts.filter(col("id").gt(after));
        }
        let rows = posts
            .select(["id", "fields"])
            .order_by("id")
            .limit(PAGE as u64)
            .into_query()
            .select()
            .await?;
        for row in &rows {
            after = Some(row.try_get("id")?);
            let fields: Json = row.try_get("fields")?;
            match &fields[name] {
                Json::Null => {}
                Json::Number(_) => numbers = true,
                Json::Bool(_) => bools = true,
                Json::String(text) => {
                    others = true;
                    lines |= text.contains('\n');
                }
                _ => others = true,
            }
        }
        if rows.len() < PAGE {
            break;
        }
    }
    Ok(match (numbers, bools, others) {
        (true, false, false) => json!({ "type": "number" }),
        (false, true, false) => json!({ "type": "true_false" }),
        _ if lines => json!({ "type": "text", "multiline": true }),
        _ => json!({ "type": "text" }),
    })
}

fn is_field_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// The setting again, for the version that reads it. The definitions keep what they say too, and are set
/// aside with their table.
async fn to_settings(db: &Connection) -> laravel::Result<()> {
    let groups = groups(db).await?;
    for mut post_type in post_types(db).await? {
        let here = groups
            .iter()
            .filter(|group| group.locations.contains(&place(&post_type.name)));
        let names: Vec<Json> = here
            .flat_map(|group| &group.definitions)
            .filter(|definition| is_shared(definition))
            .map(|definition| definition["name"].clone())
            .collect();
        if !names.is_empty() {
            post_type.settings.insert(SETTING.into(), Json::Array(names));
            save_settings(db, post_type).await?;
        }
    }
    Ok(())
}
