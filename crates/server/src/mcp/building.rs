//! What the tools for building a page do (record 0005, decisions 10b, 37 and 38): what there is to build with, the page as
//! text, and what could be better on it.

use componentor_core::Error;
use componentor_core::access::Caller;
use componentor_core::content::{design, language};
use componentor_core::operations::{Changes, Content, Designs, EditedEntry, EntryView};
use componentor_core::page::{Elements, Page, ready_sections};
use serde_json::{Map, Value as Json, json};

use super::tools::Arguments;
use crate::api::ServerHost;
use crate::limits::Counted;

/// How a page is written as text, for whoever has never seen one.
const AS_TEXT: &str = "Write the page as in `example`: `<heading level=\"2\">Bread</heading>`. A setting is an attribute. \
                       `style=\"gap: space.4\"` is for every width, `style.tablet` and `style.phone` for narrower ones. In a \
                       text, `<b>`, `<i>`, `<br>` and `<a href=\"/about\">` work. Sections go outermost.";

/// What a check without a browser can't find.
const NOT_CHECKED: &str =
    "This doesn't look at the page. Whether it looks good, and how it is on a phone, somebody has to see.";

/// What an element is called in a page as text.
fn tag(ty: &str) -> String {
    ty.strip_prefix("core/")
        .map_or_else(|| ty.replace('/', ":"), str::to_owned)
}

/// The elements in short, or everything about one.
pub(super) fn elements(host: &ServerHost, elements: &Elements, wanted: Option<&str>) -> componentor_core::Result<Json> {
    let catalog = elements.catalog("en");
    let all = catalog["elements"].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |one: &Json| tag(one["type"].as_str().unwrap_or_default());
    let inside = |one: &Json| match &one["holds"] {
        Json::Array(types) => types.iter().filter_map(Json::as_str).map(tag).collect(),
        Json::Null => Json::Null,
        any => any.clone(),
    };
    let Some(wanted) = wanted else {
        let elements = all.iter().map(|one| {
            let mut json = json!({ "name": name(one), "is": one["description"] });
            if !inside(one).is_null() {
                json["takes_inside"] = inside(one);
            }
            json
        });
        return Ok(json!({ "elements": elements.collect::<Json>(), "how": AS_TEXT }));
    };
    let one = all.iter().find(|one| one["type"] == wanted || name(one) == wanted);
    let one = one.ok_or_else(|| {
        let names: Vec<_> = all.iter().map(name).collect();
        let wanted: String = wanted.chars().take(60).collect();
        Error::Invalid(format!(
            "there is no element {wanted:?}. There are `{}`",
            names.join("`, `")
        ))
    })?;
    let values = |choices: &Json| -> Json {
        let choices = choices.as_array().into_iter().flatten();
        choices.map(|choice| choice["value"].clone()).collect()
    };
    let settings = one["settings"].as_array().into_iter().flatten().map(|setting| {
        let mut json = setting.clone();
        json.as_object_mut().map(|json| json.remove("label"));
        if json["choices"].is_array() {
            json["choices"] = values(&json["choices"]);
        }
        if json["type"] == "icon" {
            json["choices"] = elements.icons().collect();
        }
        json
    });
    let groups = one["styles"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut styles = Map::new();
    for group in catalog["styles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|group| groups.contains(&group["name"]))
    {
        for property in group["properties"].as_array().into_iter().flatten() {
            let takes = if property["choices"].is_array() {
                values(&property["choices"])
            } else {
                property["tokens"]
                    .as_str()
                    .map_or_else(|| property["type"].clone(), |group| format!("{group}.…").into())
            };
            styles.insert(property["name"].as_str().unwrap_or_default().to_owned(), takes);
        }
    }
    let mut example = one["example"].clone();
    example["type"] = one["type"].clone();
    if let Some(holder) = one["only_in"][0].as_str() {
        example = json!({ "type": holder, "slots": { "default": [example] } });
    }
    let example = Page::from_new_json(&json!({ "root": [example] }), elements, host)?.to_text(false);
    let mut json = json!({
        "name": name(one),
        "is": one["description"],
        "settings": settings.collect::<Json>(),
        "style": styles,
        "example": example,
    });
    if !inside(one).is_null() {
        json["takes_inside"] = inside(one);
    }
    if settings_have_icon(one) {
        json["icons"] = elements.icons().collect();
    }
    Ok(json)
}

fn settings_have_icon(element: &Json) -> bool {
    let mut settings = element["settings"].as_array().into_iter().flatten();
    settings.any(|setting| setting["type"] == "icon")
}

/// The design of the site in short, or one of the sections that are made already.
pub(super) async fn design_of(
    storage: &Counted,
    host: &ServerHost,
    caller: &Caller,
    section: Option<&str>,
) -> laravel::Result<Json> {
    let view = Designs::new(storage, host).get(caller).await?;
    let main = language::main(storage).await?;
    let sections = ready_sections(main.as_str());
    let sections = sections.as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(wanted) = section {
        let found = sections.iter().find(|one| one["name"] == wanted);
        let found = found.ok_or_else(|| {
            let names: Vec<_> = sections.iter().filter_map(|one| one["name"].as_str()).collect();
            Error::Invalid(format!("there is no such section. There are `{}`", names.join("`, `")))
        })?;
        return Ok(json!({ "section": wanted, "text": found["text"] }));
    }
    let json = view.to_json();
    let mut tokens = Map::new();
    for (group, all) in json["tokens"].as_object().into_iter().flatten() {
        let all = all.as_array().into_iter().flatten();
        let short = |token: &Json| {
            let name = token["name"].as_str()?.to_owned();
            // As few letters as say it: an AI chooses by the name, and seldom needs the value.
            let value = match &token["value"] {
                Json::Object(value) if value.contains_key("light") => json!([value["light"], value["dark"]]),
                Json::Object(value) if value.contains_key("from") => value["to"].clone(),
                Json::Object(_) => Json::Null,
                value => value.clone(),
            };
            Some((name, value))
        };
        tokens.insert(group.clone(), all.filter_map(short).collect::<Map<_, _>>().into());
    }
    let styles = view
        .design
        .styles()
        .iter()
        .map(|(name, style)| json!({ "named": name, "for": tag(&style.element), "is_called": style.name }));
    Ok(json!({
        "tokens": tokens,
        "named_styles": styles.collect::<Json>(),
        "ready_sections": sections.iter().map(|one| one["name"].clone()).collect::<Json>(),
        "note": "A color is for light and for dark pages. Use tokens in `style`, never values of your own. A named style is \
                 `named: its-name` in `style`. Ask for a ready section by its name, and change its words.",
    }))
}

/// What could be better on the working copy of an entry.
pub(super) async fn check(storage: &Counted, entry: &EntryView) -> laravel::Result<Json> {
    let (design, _) = design::load(storage).await?;
    let advice = entry.page.advice(&design);
    Ok(json!({
        "id": entry.id.to_string(),
        "version": entry.version.to_string(),
        "advice": advice.iter().map(|one| one.to_json()).collect::<Json>(),
        "note": NOT_CHECKED,
    }))
}

/// Do these changes to an entry, or only see what would come of them.
pub(super) async fn change(
    content: &Content<'_, Counted, ServerHost>,
    caller: &Caller,
    arguments: &Arguments,
    changes: Changes<'_>,
    only_try: bool,
) -> componentor_core::Result<EditedEntry> {
    let (id, version) = (arguments.entry()?, arguments.version()?);
    if only_try {
        return content.only_try(caller, id, version, changes).await;
    }
    match changes {
        Changes::Edits(edits) => content.edit(caller, id, version, edits).await,
        Changes::Text(text) => content.edit_as_text(caller, id, version, text).await,
    }
}
