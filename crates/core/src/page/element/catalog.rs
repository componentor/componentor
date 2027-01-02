//! What there is to build with, told to people and to AI tools from the same place.

use std::sync::LazyLock;

use serde_json::{Map, Value as Json, json};

use super::{DEFAULT_SLOT, Definition, Elements, Holds, Kind, LANGUAGES, Setting, Words, closest};
use crate::icons;
use crate::page::style::Screens;
use crate::page::{motion, style, value};

/// The names of the styles, and of the groups of elements.
pub(in crate::page) static WORDS: LazyLock<[Words; LANGUAGES.len()]> = LazyLock::new(|| {
    // The files are built in, so a mistake in one is found by the first test.
    let read = |file| Words::read(file).unwrap_or_else(|error| panic!("the names of the styles: {error}"));
    [
        read(include_str!("../../../styles/languages/en.ftl")),
        read(include_str!("../../../styles/languages/nb.ftl")),
    ]
});

/// `fontSize` as `font-size`, as texts are called.
fn kebab(name: &str) -> String {
    let mut found = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() {
            found.push('-');
        }
        found.push(letter.to_ascii_lowercase());
    }
    found
}

fn describe(property: &style::Property, words: &Words) -> Json {
    let mut json = property.describe();
    json["name"] = property.name.into();
    let text = format!("property-{}", kebab(property.name));
    json["label"] = words.get(&text).into();
    if let Some(help) = words.get(&format!("{text}-help")) {
        json["help"] = help.into();
    }
    for one in json["choices"].as_array_mut().into_iter().flatten() {
        let name = one.as_str().unwrap_or_default().to_owned();
        // A shape, such as `16:9`, is its own name.
        let label = words.get(&format!("choice-{name}")).unwrap_or(&name);
        *one = json!({ "value": name, "label": label });
    }
    json
}

impl Elements {
    /// Everything that a page can be made of, with names and explanations in the closest language to `language` that
    /// they are written in: the elements with their settings, the styles, and the icons. `of_page` is the language of the
    /// page that is built, for what a new element begins with.
    #[must_use]
    pub fn catalog(&self, language: &str, of_page: &str) -> Json {
        let (language, of_page) = (closest(language), closest(of_page));
        let words = &WORDS[language];
        // Those from a plugin are in a group with its name.
        let mut groups: Vec<(&str, Option<&str>)> = Vec::new();
        for definition in self.all() {
            let label = match &definition.from {
                Some(from) => Some(from.name[language].as_str()),
                None => words.get(&format!("elements-{}", definition.group())),
            };
            if !groups.iter().any(|(name, _)| *name == definition.group()) {
                groups.push((definition.group(), label));
            }
        }
        let group = |(name, label): (&str, Option<&str>)| json!({ "name": name, "label": label });
        let styles = style::groups().map(|(name, properties)| {
            json!({
                "name": name,
                "label": words.get(&format!("styles-{name}")),
                "properties": properties.map(|property| describe(property, words)).collect::<Json>(),
            })
        });
        let widths = style::WIDTHS
            .iter()
            .enumerate()
            .map(|(index, name)| json!({ "name": name, "label": words.get(&format!("width-{name}")), "below": Screens::USUAL.below(index) }));
        json!({
            "language": LANGUAGES[language],
            "groups": groups.into_iter().map(group).collect::<Json>(),
            "elements": self.all_and_off().map(|definition| definition.describe(language, of_page)).collect::<Json>(),
            "styles": styles.collect::<Json>(),
            "motion": motion::ALL.iter().map(|property| describe(property, words)).collect::<Json>(),
            "widths": widths.collect::<Json>(),
            "icons": icons::ours().iter().map(|icon| of_icon(icon, LANGUAGES[language])).collect::<Json>(),
        })
    }

    /// What people call the newest version of this type, in the closest language.
    #[must_use]
    pub fn name_of(&self, ty: &str, language: &str) -> Option<&str> {
        self.newest(ty)?.words[closest(language)].get("name")
    }

    /// The names of the icons that an element can show.
    pub fn icons(&self) -> impl Iterator<Item = &'static str> {
        icons::ours().iter().map(|icon| icon.name.as_str())
    }

    /// A JSON Schema for each type, as someone sends in a new element of it. The documentation of the API and what AI
    /// tools are told about elements come from here.
    #[must_use]
    pub fn schemas(&self) -> Vec<Json> {
        self.all().map(|definition| definition.schema()).collect()
    }
}

/// The JSON Schemas of a style, and of what it says for one width.
#[must_use]
pub fn style_schemas() -> [Json; 2] {
    let one = |about: &str| json!({ "$ref": "#/components/schemas/StyleProperties", "description": about });
    let about = format!(
        "How an element looks. Leave it out for the look of the site, which is usually best. Use tokens before values \
         of your own: they follow the site's design, in light and dark. The tokens are {}. The site can have more. An \
         element takes only some of the properties.",
        style::tokens_in_words(false)
    );
    let mut properties = Map::new();
    for property in style::ALL {
        properties.insert(property.name.into(), property.schema());
    }
    for (pair, both) in style::PAIRS {
        let about = format!("`{}` at once.", both.join("` and `"));
        properties.insert(pair.into(), json!({ "type": "string", "description": about }));
    }
    [
        json!({
            "type": "object", "description": about,
            "properties": {
                "base": one("On every width."),
                "tablet": one("On tablets and phones, where it differs: below `screen.tablet` of the design, which is 1024 pixels from the start."),
                "phone": one("On phones, where it differs: below `screen.phone`, which is 768 pixels from the start."),
                "motion": {
                    "type": ["object", "null"],
                    "properties": motion::ALL.iter().map(|property| (property.name.to_owned(), property.schema())).collect::<Map<_, _>>(),
                    "additionalProperties": false,
                    "description": format!(
                        "How it moves, on every width. `seen` is when it comes into view, and with `each` what is in it \
                                    comes one after another. `scroll` makes a picture move slower than the page. `hover` is when \
                                    somebody points at it, has the focus on it or presses it. Whoever has asked for less motion \
                                    gets none, and what is in view when the page opens never waits. The tokens are {}.",
                        style::tokens_in_words(true),
                    ),
                },
                "called": {
                    "type": ["string", "null"],
                    "description": "What people call the element where they build, such as \"Opening hours\". Visitors \
                                    never get it.",
                },
                "named": {
                    "type": ["string", "null"],
                    "description": "The short name of one of the site's named styles for this type of element, such as \
                                    `primary-button`. The element gets its look, and follows it when it changes. The \
                                    design of the site says which there are.",
                },
                "class": {
                    "type": ["string", "null"],
                    "description": "Names of your own for the element, with spaces between, such as `card wide`. CSS that \
                                    somebody writes for the page or the site finds it by them, as `.card`.",
                },
                "css": {
                    "type": ["string", "null"],
                    "description": "CSS for this element and what is in it, and for nothing else on the page. Properties \
                                    are for the element itself, and so is `&`: `padding: 2rem; &:hover { translate: 0 \
                                    -4px }`. Of a `core/css`, it's for the whole page. The tokens are variables, such as \
                                    `var(--color-accent)`. There's no `@import`, and `url()` is only for the site's own \
                                    files: `url(\"picture:\")` with the id of a picture after the colon. Only \
                                    administrators can write CSS.",
                },
                "from": {
                    "type": ["object", "null"],
                    "additionalProperties": { "type": ["string", "null"] },
                    "description": "Settings that fill themselves in, such as `{\"text\": \"By {entry.author}\"}`. What the \
                                    setting has itself is shown when there is none.",
                },
            },
            "additionalProperties": false,
        }),
        json!({ "type": "object", "properties": properties, "additionalProperties": false }),
    ]
}

impl Definition {
    fn describe(&self, language: usize, of_page: usize) -> Json {
        let text = |name: &str| self.text_in(language, name);
        let setting = |setting: &Setting| {
            let mut json = setting.describe();
            json["name"] = setting.name.as_str().into();
            // What it can show of the entry or the site instead of what is written here.
            if let Some(values) = value::names_for(&setting.kind) {
                json["values"] = values.into();
            }
            json["label"] = text(&format!("setting-{}", setting.name)).into();
            if let Some(help) = text(&format!("setting-{}-help", setting.name)) {
                json["help"] = help.into();
            }
            if setting.required {
                json["required"] = true.into();
            }
            if let Kind::Select(choices) = &setting.kind {
                let label = |choice: &String| text(&format!("choice-{}-{choice}", setting.name));
                let choices = choices.iter();
                json["choices"] = choices
                    .map(|choice| json!({ "value": choice, "label": label(choice) }))
                    .collect();
            }
            json
        };
        let mut json = json!({
            "type": self.name,
            "version": self.version,
            "group": self.group(),
            "icon": self.icon,
            "label": text("name"),
            "description": text("description"),
            "settings": self.settings.iter().map(setting).collect::<Json>(),
            "styles": self.styles,
            "motion": motion::taken_by(self).iter().map(|property| property.name).collect::<Json>(),
            "starts": self.starts,
            "example": self.example[of_page],
        });
        match &self.holds {
            Holds::Nothing => {}
            Holds::Anything => json["holds"] = "anything".into(),
            Holds::Only { types, .. } => json["holds"] = json!(types),
        }
        if !self.only_in.is_empty() {
            json["only_in"] = json!(self.only_in);
        }
        if self.alone {
            json["alone"] = true.into();
        }
        if !self.outside.is_empty() {
            json["outside"] = json!(self.outside);
        }
        if let Some(from) = &self.from {
            json["from"] = from.name[language].as_str().into();
            if from.is_off {
                // Only for what is on a page already.
                json["is_off"] = true.into();
            }
        }
        json
    }

    /// The group it's in, for people. Those of a plugin are together.
    fn group(&self) -> &str {
        match (&self.from, self.name.split_once('/')) {
            (Some(_), Some((pack, _))) => pack,
            _ => &self.group,
        }
    }

    fn schema(&self) -> Json {
        let mut props = Map::new();
        let mut required = Vec::new();
        for setting in &self.settings {
            let mut schema = setting.schema();
            if let Some(help) = self.text_in(0, &format!("setting-{}-help", setting.name)) {
                let first = schema["description"].as_str().map(|first| format!("{first} "));
                schema["description"] = format!("{}{help}", first.unwrap_or_default()).into();
            }
            props.insert(setting.name.clone(), schema);
            if setting.required || setting.name == "text" {
                required.push(setting.name.as_str());
            }
        }
        if self.has_marks() {
            let marks = json!({ "type": "array", "items": { "$ref": "#/components/schemas/Mark" } });
            props.insert("marks".into(), marks);
        }
        let takes: Vec<_> = self.properties.iter().map(|property| property.name).collect();
        let moves: Vec<_> = motion::taken_by(self).iter().map(|property| property.name).collect();
        let moves = match moves.is_empty() {
            true => String::new(),
            false => format!(" `motion` takes `{}`.", moves.join("`, `")),
        };
        let mut schema = json!({
            "type": "object",
            "description": self.text_in(0, "description"),
            "properties": {
                "type": { "const": self.name },
                "id": { "type": "string", "description": "Leave it out for a new one." },
                "version": { "type": "integer", "description": "Can be left out." },
                "props": {
                    "type": "object", "properties": props, "required": required, "additionalProperties": false,
                },
                "style": {
                    "$ref": "#/components/schemas/Style",
                    "description": format!("Takes `{}`.{moves}", takes.join("`, `")),
                },
            },
            "required": if required.is_empty() { vec!["type"] } else { vec!["type", "props"] },
            "additionalProperties": false,
        });
        let holds = match &self.holds {
            Holds::Nothing => return schema,
            Holds::Anything => "Holds any element that can be on a page.".to_owned(),
            Holds::Only { types, .. } => format!("Holds `{}`.", types.join("` and `")),
        };
        schema["properties"]["slots"] = json!({
            "type": "object",
            "description": holds,
            "properties": {
                DEFAULT_SLOT: { "type": "array", "items": { "$ref": "#/components/schemas/NewElement" } },
            },
            "additionalProperties": false,
        });
        schema
    }
}

impl Setting {
    fn describe(&self) -> Json {
        match &self.kind {
            Kind::RichText => json!({ "type": "rich_text" }),
            Kind::Text { most } => json!({ "type": "text", "max": most }),
            Kind::Number { min, max } => json!({ "type": "number", "min": min, "max": max }),
            Kind::Amount { min, max } => json!({ "type": "number", "min": min, "max": max, "whole": false }),
            Kind::TrueFalse => json!({ "type": "true_false" }),
            Kind::Select(_) => json!({ "type": "select" }),
            Kind::Image => json!({ "type": "image" }),
            Kind::Link => json!({ "type": "link" }),
            Kind::Icon => json!({ "type": "icon" }),
            Kind::Video => json!({ "type": "video" }),
            Kind::Menu => json!({ "type": "menu" }),
            Kind::EntryType => json!({ "type": "entry_type" }),
            Kind::EntryField { has_rows: true } => json!({ "type": "entry_rows" }),
            Kind::EntryField { has_rows: false } => json!({ "type": "entry_text" }),
        }
    }

    fn schema(&self) -> Json {
        match &self.kind {
            Kind::RichText | Kind::Video => json!({ "type": "string" }),
            Kind::Text { most } => json!({ "type": "string", "maxLength": most }),
            Kind::Number { min, max } => json!({ "type": "integer", "minimum": min, "maximum": max }),
            Kind::Amount { min, max } => json!({ "type": "number", "minimum": min, "maximum": max }),
            Kind::TrueFalse => json!({ "type": "boolean" }),
            Kind::Select(choices) => json!({ "enum": choices }),
            Kind::Image => json!({ "type": "string", "description": "The id of a picture in the library." }),
            Kind::Menu => json!({
                "type": "string",
                "description": "The id of a menu, or `header` or `footer` for the one that is chosen for that place.",
            }),
            Kind::EntryType => json!({ "type": "string", "description": "The name of a type, such as `post`." }),
            Kind::EntryField { has_rows: true } => json!({
                "type": "string",
                "description": "A field of the entry with a list in it, such as `field.stops`. In a row it can be `row.days`.",
            }),
            Kind::EntryField { has_rows: false } => json!({
                "type": "string",
                "description": "A field of the entry with a formatted text in it, such as `field.story`, or `row.story` in a row.",
            }),
            Kind::Link => json!({
                "type": "string",
                "description": "An address: on this site, such as `/about`, or with `https://`, `mailto:` or `tel:`.",
            }),
            Kind::Icon => {
                let mut names: Vec<_> = icons::ours().iter().map(|icon| icon.name.as_str()).collect();
                if !self.required {
                    names.insert(0, "");
                }
                json!({ "anyOf": [
                    { "enum": names },
                    { "type": "string", "description": "The id of an icon in a set of the site." },
                ] })
            }
        }
    }
}

/// An icon for whoever chooses one: its name, what it's called, the words to find it by, and the drawing.
fn of_icon(icon: &icons::Ours, language: &str) -> Json {
    json!({ "name": icon.name, "label": icon.label(language), "words": icon.words(language), "path": icon.path })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_labels(json: &Json, at: &str) {
        match json {
            Json::Object(object) => {
                assert!(
                    !object.get("label").is_some_and(Json::is_null),
                    "no label at {at}: {json}"
                );
                for (key, value) in object {
                    check_labels(value, &format!("{at}.{key}"));
                }
            }
            Json::Array(list) => list.iter().for_each(|one| check_labels(one, at)),
            _ => {}
        }
    }

    /// Whatever a person or an AI tool can choose has a name in every language, and no name is left over.
    #[test]
    fn everything_has_a_name_in_every_language() {
        let elements = Elements::built_in();
        for (language, words) in LANGUAGES.iter().zip(&*WORDS) {
            let catalog = elements.catalog(language, language);
            assert_eq!(catalog["language"], *language);
            check_labels(&catalog, language);
            let mut wanted: Vec<String> = Vec::new();
            let mut all: Vec<Vec<&style::Property>> = vec![motion::ALL.iter().collect()];
            for (group, properties) in style::groups() {
                wanted.push(format!("styles-{group}"));
                all.push(properties.collect());
            }
            for properties in all {
                for property in properties {
                    wanted.push(format!("property-{}", kebab(property.name)));
                    let described = property.describe();
                    for choice in described["choices"].as_array().into_iter().flatten() {
                        let name = format!("choice-{}", choice.as_str().unwrap());
                        assert!(property.name == "ratio" || words.get(&name).is_some(), "{name}");
                        wanted.push(name);
                    }
                }
            }
            let groups = elements
                .all()
                .map(|definition| format!("elements-{}", definition.group));
            wanted.extend(groups);
            wanted.extend(style::WIDTHS.iter().map(|name| format!("width-{name}")));
            // What a visitor reads on the button of a background.
            wanted.extend(["behind-show", "behind-from"].map(str::to_owned));
            for name in words.names() {
                let of = name.strip_suffix("-help").unwrap_or(name);
                assert!(wanted.iter().any(|one| one == of), "nobody uses {name}");
            }
        }
        for definition in elements.all() {
            let names = |words: &Words| words.names().map(str::to_owned).collect::<Vec<_>>();
            let [en, nb] = &definition.words;
            assert_eq!(names(en), names(nb), "{}", definition.name);
            let needed = definition.needed_texts();
            for name in en.names() {
                let of = name.strip_suffix("-help").unwrap_or(name);
                assert!(
                    needed.iter().any(|one| one == of),
                    "{}: nobody uses {name}",
                    definition.name
                );
            }
        }
    }
}
