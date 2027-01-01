//! What the tools for building a page do (record 0005, decisions 10b, 37 and 38): what there is to build with, the page as
//! text, and what could be better on it.

use std::collections::BTreeSet;

use componentor_core::Error;
use componentor_core::access::{Access, Action, Caller, Subject};
use componentor_core::content::template::{self, Part};
use componentor_core::content::{design, fields, language, post_type};
use componentor_core::operations::{Changes, Content, Designs, EditedEntry, EntryView, Host as _};
use componentor_core::page::{Elements, Page, design_for, design_of_all, ready_parts, ready_sections, value_names};
use componentor_core::schema::Location;
use serde_json::{Map, Value as Json, json};

use super::tools::Arguments;
use crate::api::ServerHost;
use crate::changes::SystemRandom;
use crate::http::handlers::visitors::site_for_building;
use crate::limits::Counted;

/// How a page is written as text, for whoever has never seen one.
const AS_TEXT: &str = "Write the page as in `example`: `<heading level=\"2\">Bread</heading>`. A setting is an attribute. \
                       `style=\"gap: space.4\"` is for every width, `style.tablet` and `style.phone` for narrower ones. \
                       `motion=\"seen: fade; speed: speed.slow\"` moves it. In a text, `<b>`, `<i>`, `<br>` and `<a href=\"/about\">` work. Sections go outermost, and so does a `<progress/>`. \
                       For what nothing else can do, `css=\"&:hover { translate: 0 -4px }\"` is for that element, and \
                       `<css>.card { … }</css>`, outermost, for the page: `class=\"card\"` gives an element a name. Tokens are \
                       variables, `var(--color-accent)`, and pictures are `url(\"picture:id\")`. Prefer styles and tokens.";

/// How a setting gets its value from the entry or the site.
const FROM: &str = "`from.text=\"By {entry.author}\"` on an element fills a setting in by itself: from the entry that is shown, from \
                    each one inside `<entries>`, or from the site. `{field.price}` is a field of it, `{field.address.street}` one in a group. What the \
                    setting has itself is shown when there is none. `values` has the names, by the type of the setting. The \
                    rows of a list are `<rows field=\"field.stops\">`, with what is in each inside, such as \
                    `<paragraph from.text=\"{row.day}\"/>`, or `{row.quote.words}` when it's mixed. A text with formatting is \
                    `<formatted field=\"field.story\"/>`.";

/// How templates work, for whoever may work on them.
pub(super) const TEMPLATES: &str = "A template is an entry of the type `_template`, so the same tools make, change and publish it. `part` \
     says what it is: the `header` or the `footer` of every page, `single` (what is around the text of a post or a page, which goes \
     where `<content/>` is), `list` (the newest posts, at `/`, or at `/post` when a page is the front page) or `not_found`. `where` says where it's used, as rows of `does` (`show` or \
     `hide`), `what` (`site`, `front`, `type`, `entry`, `not_found` or `language`) and `of` (the name of the type, the \
     `translation_group` of the entry, or the language). Without it, it's used everywhere. Of several, visitors see the one for just \
     that page, then the one for its type, and of two alike the one that was published last. It changes every page it's on when it's \
     published, so show the person a preview first. get_design has ready ones under `ready_templates`: `fields-` with the name of a type shows every field of it.";

/// What a check without a browser can't find.
const NOT_CHECKED: &str =
    "This doesn't look at the page. Whether it looks good, and how it is on a phone, somebody has to see.";

/// What an element is called in a page as text.
fn tag(ty: &str) -> String {
    ty.strip_prefix("core/")
        .map_or_else(|| ty.replace('/', ":"), str::to_owned)
}

/// What a value of a style is, when its type doesn't say it.
fn in_words(ty: &str) -> Option<&'static str> {
    Some(match ty {
        "fill" => {
            "layers, the one on top first: linear(120deg, color.…, color.… 80%), radial(60% 40% at 50% 0%, color.…/40%, \
             transparent), or none"
        }
        "picture" => "the id of a picture, or none",
        "video" => "an address at YouTube or Vimeo, the id of a picture that has a video (`film`), or none",
        "icon" => "the name of an icon, or none",
        _ => return None,
    })
}

/// The elements in short, or everything about one. Its example is in the main language of the site.
pub(super) async fn elements(storage: &Counted, host: &ServerHost, wanted: Option<&str>) -> laravel::Result<Json> {
    let (elements, main) = (&host.elements(), language::main(storage).await?);
    let catalog = elements.catalog("en", main.as_str());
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
        let values: Map<_, _> = value_names()
            .into_iter()
            .map(|(kind, names)| (kind.to_owned(), json!(names)))
            .collect();
        return Ok(
            json!({ "elements": elements.collect::<Json>(), "how": AS_TEXT, "fills_in": FROM, "values": values }),
        );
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
    let takes = |property: &Json| -> (String, Json) {
        let takes = if property["choices"].is_array() {
            values(&property["choices"])
        } else if let Some(words) = property["type"].as_str().and_then(in_words) {
            words.into()
        } else {
            property["tokens"]
                .as_str()
                .map_or_else(|| property["type"].clone(), |group| format!("{group}.…").into())
        };
        (property["name"].as_str().unwrap_or_default().to_owned(), takes)
    };
    let mut styles = Map::new();
    for group in catalog["styles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|group| groups.contains(&group["name"]))
    {
        styles.extend(group["properties"].as_array().into_iter().flatten().map(takes));
    }
    let its = one["motion"].as_array().map(Vec::as_slice).unwrap_or_default();
    let motion = catalog["motion"].as_array().into_iter().flatten();
    let motion: Map<_, _> = motion
        .filter(|property| its.contains(&property["name"]))
        .map(takes)
        .collect();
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
    if !motion.is_empty() {
        json["motion"] = motion.into();
    }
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

/// For each type of the site's own: a template around one entry that shows every field, and a section that lists them all.
async fn of_types(storage: &Counted, elements: &Elements) -> componentor_core::Result<(Vec<Json>, Vec<Json>)> {
    let mut types = post_type::list(storage).await?;
    types.retain(|ty| !ty.hidden && ty.name != template::TYPE && !["post", "page"].contains(&ty.name.as_str()));
    let at: Vec<_> = types.iter().map(|ty| Location::PostType(ty.name.clone())).collect();
    let (mut around, mut lists) = (Vec::new(), Vec::new());
    for (ty, fields) in types.iter().zip(fields::of_each(storage, &at).await?) {
        let one = design_for(&ty.name, &fields.offers(), elements, &SystemRandom)?;
        let all = design_of_all(&ty.name, &ty.label, &fields, elements, &SystemRandom)?;
        around.push(json!({ "name": format!("fields-{}", ty.name), "text": one.to_text(false) }));
        lists.push(json!({ "name": format!("list-{}", ty.name), "text": all.to_text(false) }));
    }
    Ok((around, lists))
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
    let sections = ready_sections(main.as_str(), main.as_str());
    let mut sections = sections.as_array().cloned().unwrap_or_default();
    let (around, lists) = of_types(storage, &host.elements()).await?;
    sections.extend(lists);
    let mut templates = Vec::new();
    let access = Access::load(storage, caller).await?;
    if access.check(Action::Edit, &Subject::of_type(template::TYPE)).is_ok() {
        let (site, _) = site_for_building(&main, BTreeSet::new(), host.elements()).await?;
        for part in Part::ALL {
            let mut ready = ready_parts(part, main.as_str(), main.as_str(), &site);
            if let (Part::Single, Json::Array(ready)) = (part, &mut ready) {
                ready.extend(around.iter().cloned());
            }
            templates.push((part, ready));
        }
    }
    let of_parts = || {
        templates
            .iter()
            .flat_map(|(_, all)| all.as_array().into_iter().flatten())
    };
    if let Some(wanted) = section {
        let found = sections.iter().chain(of_parts()).find(|one| one["name"] == wanted);
        let found = found.ok_or_else(|| {
            let names: Vec<_> = sections
                .iter()
                .chain(of_parts())
                .filter_map(|one| one["name"].as_str())
                .collect();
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
    let fonts = view.design.fonts().iter().map(|(short, family)| {
        let weights = family.files.iter().map(|file| {
            let (least, most) = file.weight;
            json!({ "weight": [least, most], "italic": file.is_italic })
        });
        json!({ "token": format!("font.{short}"), "name": family.name, "files": weights.collect::<Json>() })
    });
    let mut json = json!({
        "version": view.version,
        "css": view.design.css(),
        "fonts": fonts.collect::<Json>(),
        "tokens": tokens,
        "named_styles": styles.collect::<Json>(),
        "ready_sections": sections.iter().map(|one| one["name"].clone()).collect::<Json>(),
        "note": "A color is for light and for dark pages. Use tokens in `style`, and never colors of your own. An exact length, such as `61px`, is for whoever asks for just that. A named style is \
                 `named: its-name` in `style`. Ask for a ready section by its name, and change its words.",
    });
    if !templates.is_empty() {
        let names = |all: &Json| -> Json {
            all.as_array()
                .into_iter()
                .flatten()
                .map(|one| one["name"].clone())
                .collect()
        };
        let ready = templates
            .iter()
            .map(|(part, all)| (part.as_str().to_owned(), names(all)));
        json["ready_templates"] = ready.collect::<Map<_, _>>().into();
    }
    Ok(json)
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
