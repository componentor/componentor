use std::collections::{BTreeMap, BTreeSet};

use componentor_migrations::Release;
use componentor_plugin_sdk::hooks::Hook;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::parts::{self, Address, AdminPage, Brought, Heard, Resource, Time, Tool};
use crate::settings::{self, Setting};
use crate::tables::{self, Table};
use crate::types::{self, ContentType};
use crate::{InOrder, Permission, Wrong};

/// The format that this version writes and reads.
const FORMAT: u32 = 1;
/// Longer than any honest `plugin.json`.
const LONGEST: usize = 256 * 1024;
pub(crate) const LONGEST_NAME: usize = 80;
pub(crate) const LONGEST_TEXT: usize = 1_000;
const MOST_PERMISSIONS: usize = 100;
const MOST_FUNCTIONS: usize = 100;
/// A hook without a place among those of other plugins.
const USUAL_ORDER: i32 = 10;
/// What is shown in one line has no line ends, and nothing that turns the text around.
const TURNS: [char; 12] = [
    '\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}',
    '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Whether this can be the name of a plugin, and so of a folder.
#[must_use]
pub fn is_slug(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether this can be the name of a setting, a table or a column.
pub(crate) fn is_key(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// A text in English, and in other languages if there are any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "WrittenText", into = "WrittenText")]
pub struct Text {
    en: String,
    others: BTreeMap<String, String>,
}

impl Text {
    /// The text in this language, or in English.
    #[must_use]
    pub fn in_language(&self, tag: &str) -> &str {
        self.others.get(tag).unwrap_or(&self.en)
    }

    /// It in every language that it has.
    pub fn all(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.en).chain(self.others.values())
    }
}

/// One of the plugin's functions, which the site calls.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    /// What the site calls it with to see that it works, before the plugin is used.
    pub example: Value,
}

/// What a plugin does at a hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hooked {
    /// The function that the site calls.
    pub function: String,
    /// The lowest comes first, and among equals the name of the plugin decides.
    #[serde(default = "usual_order")]
    pub order: i32,
}

const fn usual_order() -> i32 {
    USUAL_ORDER
}

/// What `plugin.json` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// The name of its folder. Nobody else can have it on the same site.
    pub slug: String,
    pub name: Text,
    pub description: Text,
    pub version: Release,
    pub author: String,
    /// The oldest version of the site that it works with.
    pub needs: Release,
    pub permissions: BTreeSet<Permission>,
    pub functions: BTreeMap<String, Function>,
    pub hooks: BTreeMap<Hook, Hooked>,
    /// In the order of the page.
    pub settings: Vec<Setting>,
    pub tables: BTreeMap<String, Table>,
    /// By the name of the folder in `elements/`, in the order that people see them.
    pub elements: InOrder<Brought>,
    /// By what stands after `/p/<slug>/`.
    pub addresses: BTreeMap<String, Address>,
    /// In the order of the menu.
    pub pages: Vec<AdminPage>,
    pub tools: BTreeMap<String, Tool>,
    /// By the name that addresses and code have for them.
    pub types: BTreeMap<String, ContentType>,
    /// Its own in the site's API, by the name in the address.
    pub api: BTreeMap<String, Resource>,
    /// What it does by itself, by its name.
    pub times: BTreeMap<String, Time>,
    /// The hooks that other plugins can answer, and what people call them.
    pub offers: BTreeMap<String, Text>,
    /// The hooks of other plugins that it answers, as `<plugin>:<hook>`.
    pub answers: BTreeMap<String, Hooked>,
    /// What other plugins can tell it, by its name.
    pub hears: BTreeMap<String, Heard>,
    /// What it tells other plugins, as `<plugin>:<name>`.
    pub tells: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum WrittenText {
    One(String),
    Each(BTreeMap<String, String>),
}

/// A name inside a part that is read as it's written.
impl TryFrom<WrittenText> for Text {
    type Error = Wrong;

    fn try_from(written: WrittenText) -> Result<Self, Wrong> {
        text("name", written, LONGEST_NAME)
    }
}

impl From<Text> for WrittenText {
    fn from(text: Text) -> Self {
        let mut all = text.others;
        all.insert("en".to_owned(), text.en);
        Self::Each(all)
    }
}

/// The file as it is. Everything that this version doesn't know is refused: a plugin that relies on it wouldn't work, and
/// what it asks for would never be shown.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[allow(dead_code)] // Read before the rest.
    format: u32,
    slug: String,
    name: WrittenText,
    description: WrittenText,
    version: String,
    author: String,
    #[allow(dead_code)] // For whoever reads the file.
    license: Option<String>,
    componentor: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    functions: BTreeMap<String, Function>,
    #[serde(default)]
    hooks: BTreeMap<String, Hooked>,
    #[serde(default)]
    settings: Vec<settings::Written>,
    #[serde(default)]
    tables: BTreeMap<String, Table>,
    #[serde(default)]
    elements: InOrder<Brought>,
    #[serde(default)]
    addresses: BTreeMap<String, parts::WrittenAddress>,
    #[serde(default)]
    pages: Vec<parts::WrittenPage>,
    #[serde(default)]
    tools: BTreeMap<String, parts::WrittenTool>,
    #[serde(default)]
    types: BTreeMap<String, types::Written>,
    #[serde(default)]
    api: BTreeMap<String, parts::WrittenResource>,
    #[serde(default)]
    times: BTreeMap<String, parts::WrittenTime>,
    #[serde(default)]
    offers: BTreeMap<String, parts::WrittenOffer>,
    #[serde(default)]
    hears: BTreeMap<String, parts::WrittenHeard>,
    #[serde(default)]
    tells: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Format {
    format: Option<u32>,
}

pub(crate) fn wrong(why: impl Into<String>) -> Wrong {
    Wrong::Manifest(why.into())
}

pub(crate) fn text(field: &str, written: WrittenText, longest: usize) -> Result<Text, Wrong> {
    let mut others = match written {
        WrittenText::One(en) => BTreeMap::from([("en".to_owned(), en)]),
        WrittenText::Each(each) => each,
    };
    let en = others
        .remove("en")
        .ok_or_else(|| wrong(format!("`{field}` has no English text, `en`")))?;
    let text = Text { en, others };
    text.all().try_for_each(|text| line(field, text, longest))?;
    Ok(text)
}

pub(crate) fn line(field: &str, text: &str, longest: usize) -> Result<(), Wrong> {
    if text.trim().is_empty() || text.chars().count() > longest {
        return Err(wrong(format!(
            "`{field}` is empty, or has more than {longest} characters"
        )));
    }
    if text.chars().any(|sign| sign.is_control() || TURNS.contains(&sign)) {
        return Err(wrong(format!("`{field}` has characters that nobody can see")));
    }
    Ok(())
}

fn version(field: &str, text: &str) -> Result<Release, Wrong> {
    text.parse()
        .map_err(|_| wrong(format!("`{field}` isn't a version, such as 1.0.0")))
}

impl Manifest {
    /// Read `plugin.json`, for a site that runs `here`.
    ///
    /// # Errors
    ///
    /// Fails when something is missing, wrong or not known here.
    pub fn read(file: &[u8], here: Release) -> Result<Self, Wrong> {
        if file.len() > LONGEST {
            return Err(wrong("it's too long"));
        }
        // What a newer format has is no mistake in this one.
        let Format { format } = serde_json::from_slice(file).map_err(|error| wrong(error.to_string()))?;
        match format {
            Some(FORMAT) => {}
            Some(newer) if newer > FORMAT => return Err(Wrong::Newer(format!("format {newer}"))),
            _ => return Err(wrong(format!("`format` must be {FORMAT}"))),
        }
        // Said first when it's so, because it explains everything that isn't known here.
        let needs = serde_json::from_slice::<Value>(file)
            .ok()
            .and_then(|all| all.get("componentor")?.as_str()?.parse::<Release>().ok());
        if let Some(needs) = needs.filter(|needs| *needs > here) {
            return Err(Wrong::Newer(format!("Componentor {needs}")));
        }
        let written: Written = serde_json::from_slice(file).map_err(|error| {
            let error = error.to_string();
            if error.starts_with("unknown field") {
                Wrong::Newer(error)
            } else {
                wrong(error)
            }
        })?;
        if !is_slug(&written.slug) {
            return Err(wrong(
                "`slug` must have only small letters, digits and hyphens, and begin with a letter",
            ));
        }
        if written.permissions.len() > MOST_PERMISSIONS || written.functions.len() > MOST_FUNCTIONS {
            return Err(wrong("it has too many permissions or functions"));
        }
        line("author", &written.author, LONGEST_NAME)?;
        let (mut hooks, mut answers) = (BTreeMap::new(), BTreeMap::new());
        for (name, hooked) in written.hooks {
            if let Some((plugin, hook)) = name.split_once(':') {
                if !is_slug(plugin) || !is_key(hook) || plugin == written.slug {
                    let name = name.escape_debug();
                    return Err(wrong(format!("`{name}` can't be the hook of another plugin")));
                }
                // Nobody else has an example of what that plugin gives.
                parts::is_there(&written.functions, &format!("the hook `{name}`"), &hooked.function)?;
                answers.insert(name, hooked);
                continue;
            }
            let hook = Hook::find(&name).ok_or_else(|| Wrong::Newer(format!("the hook `{name}`")))?;
            line(&format!("function` of `{name}"), &hooked.function, LONGEST_NAME)?;
            hooks.insert(hook, hooked);
        }
        let permissions = written.permissions.iter();
        let permissions = permissions.map(|permission| permission.parse().map_err(Wrong::Newer));
        let permissions: BTreeSet<Permission> = permissions.collect::<Result<_, _>>()?;
        let all: Vec<_> = permissions.iter().cloned().collect();
        tables::check(&written.tables)?;
        for permission in &all {
            if let Permission::EmailPeople(table) = permission {
                let table = written.tables.get(table);
                if !table.is_some_and(|table| table.columns.values().any(|column| column.person)) {
                    return Err(wrong(format!("`{permission}` needs a table with a `person` in it")));
                }
            }
        }
        Ok(Self {
            settings: settings::read(written.settings, &all)?,
            tables: written.tables,
            elements: parts::elements(written.elements, &written.functions, &all)?,
            addresses: parts::addresses(written.addresses, &written.functions)?,
            pages: parts::pages(written.pages, &written.functions)?,
            tools: parts::tools(&written.slug, written.tools, &written.functions)?,
            types: types::read(written.types, &written.functions)?,
            api: parts::api(written.api, &written.functions)?,
            times: parts::times(written.times, &written.functions)?,
            offers: parts::offers(written.offers)?,
            hears: parts::hears(written.hears, &written.functions)?,
            tells: parts::tells(written.tells, &written.slug)?,
            answers,
            slug: written.slug,
            name: text("name", written.name, LONGEST_NAME)?,
            description: text("description", written.description, LONGEST_TEXT)?,
            version: version("version", &written.version)?,
            author: written.author,
            needs: version("componentor", &written.componentor)?,
            permissions,
            functions: written.functions,
            hooks,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Column, ColumnKind, WrongValue};

    fn good() -> Value {
        json!({
            "format": 1, "slug": "garden-notes", "name": { "en": "Garden notes", "nb": "Hagenotater" },
            "description": "Notes for a garden.", "version": "1.2.0", "author": "Ann Berg", "license": "MIT",
            "componentor": "0.4.0", "permissions": ["read-published:post", "read-users"],
            "functions": { "greet": { "example": { "name": "Bo" } } },
            "hooks": { "save_post": { "function": "note", "order": -5 }, "the_title": { "function": "titles" } },
        })
    }

    fn read(json: &Value) -> Result<Manifest, Wrong> {
        Manifest::read(json.to_string().as_bytes(), "0.4.2".parse().unwrap())
    }

    fn with(field: &str, value: Value) -> Result<Manifest, Wrong> {
        let mut all = good();
        all[field] = value;
        read(&all)
    }

    #[test]
    fn a_good_one_is_read() {
        let manifest = read(&good()).unwrap();
        assert_eq!(manifest.slug, "garden-notes");
        assert_eq!(manifest.name.in_language("nb"), "Hagenotater");
        assert_eq!(manifest.name.in_language("de"), "Garden notes");
        assert_eq!(manifest.description.in_language("nb"), "Notes for a garden.");
        // The sensitive ones come first.
        let permissions: Vec<_> = manifest.permissions.iter().map(ToString::to_string).collect();
        assert_eq!(permissions, ["read-users", "read-published:post"]);
        assert_eq!(manifest.functions["greet"].example, json!({ "name": "Bo" }));
        let hooks = manifest.hooks.iter();
        let hooks: Vec<_> = hooks.map(|(hook, hooked)| (hook.name(), hooked.order)).collect();
        assert_eq!(hooks, [("the_title", 10), ("save_post", -5)]);
    }

    fn mail() -> Value {
        let mut all = good();
        all["permissions"] = json!(["network:api.example.com", "mail-server:host"]);
        all["settings"] = json!([
            { "key": "way", "label": "Way", "kind": "choice", "default": "web",
              "choices": [{ "value": "web", "label": "Web" }, { "value": "mail", "label": { "en": "Mail", "nb": "Post" } }] },
            { "key": "host", "label": "Server", "kind": "text", "required": true, "when": { "way": "mail" } },
            { "key": "key", "label": "Key", "kind": "secret", "for": ["network:api.example.com", "mail-server:host"] },
        ]);
        all["tables"] = json!({
            "lists": { "columns": { "name": { "kind": "text", "required": true } } },
            "people": {
                "columns": { "email": { "kind": "text", "person": true }, "list": { "kind": "row", "of": "lists" } },
                "unique": [["list", "email"]], "index": [["email"]],
            },
        });
        all
    }

    #[test]
    fn settings_and_tables_are_read() {
        let manifest = read(&mail()).unwrap();
        let [way, host, key] = manifest.settings.as_slice() else {
            panic!("{:?}", manifest.settings)
        };
        assert_eq!((way.check(""), way.check("web")), (Ok(None), Ok(Some("web".into()))));
        assert_eq!(way.check("pigeon"), Err(WrongValue::NotAChoice));
        assert_eq!(host.check(" "), Err(WrongValue::Missing));
        let values = |way: &str| BTreeMap::from([("way".to_owned(), way.to_owned())]);
        assert!(host.counts(&values("mail")) && !host.counts(&values("web")) && !host.counts(&BTreeMap::new()));
        assert!(key.is_secret() && key.belongs_to.len() == 2);
        assert_eq!(key.check(" abc\n"), Ok(Some("abc".into())));
        assert_eq!(key.check("a\r\nb"), Err(WrongValue::NotValid));
        let mut all = mail();
        let kept =
            json!({ "key": "signs", "label": "S", "kind": "secret", "checks": true, "begins_with": ["test_", "try_"] });
        all["settings"].as_array_mut().unwrap().push(kept);
        let signs = read(&all).unwrap().settings.remove(3);
        assert!(signs.checks);
        assert_eq!(signs.check(" test_abc"), Ok(Some("test_abc".into())));
        assert_eq!(signs.check("live_abc"), Err(WrongValue::NotThisKind));
        assert!(manifest.tables["people"].columns["email"].person);
    }

    #[test]
    fn a_secret_can_only_go_where_the_plugin_may() {
        for change in [
            |all: &mut Value| all["permissions"] = json!(["mail-server:host"]),
            |all: &mut Value| all["permissions"] = json!(["network:api.example.com"]),
            |all: &mut Value| all["settings"][2]["for"] = json!([]),
            |all: &mut Value| all["settings"][1]["checks"] = json!(true),
            |all: &mut Value| all["settings"][1]["begins_with"] = json!(["a"]),
            |all: &mut Value| all["settings"][2]["for"] = json!(["read-users"]),
            |all: &mut Value| all["settings"][2]["default"] = json!("abc"),
            |all: &mut Value| all["settings"][0]["for"] = json!(["network:api.example.com"]),
            |all: &mut Value| all["settings"][1]["kind"] = json!("number"),
            |all: &mut Value| all["settings"][1]["when"] = json!({ "way": "pigeon" }),
            |all: &mut Value| all["settings"][1]["key"] = json!("way"),
            |all: &mut Value| {
                all["permissions"] = json!(["read-secret:way", "network:api.example.com", "mail-server:host"])
            },
        ] {
            let mut all = mail();
            change(&mut all);
            assert!(matches!(read(&all), Err(Wrong::Manifest(_))), "{all}");
        }
    }

    #[test]
    fn only_the_owner_says_who_gets_emails() {
        let with = |setting: Value| {
            let mut all = good();
            all["permissions"] = json!(["send-email:to"]);
            all["settings"] = json!([setting]);
            read(&all)
        };
        assert!(with(json!({ "key": "to", "label": "To", "kind": "text" })).is_ok());
        for wrong in [
            json!({ "key": "to", "label": "To", "kind": "text", "default": "me@example.com" }),
            json!({ "key": "to", "label": "To", "kind": "switch" }),
            json!({ "key": "other", "label": "To", "kind": "text" }),
        ] {
            assert!(matches!(with(wrong.clone()), Err(Wrong::Manifest(_))), "{wrong}");
        }
    }

    #[test]
    fn what_it_does_with_programs_the_clock_and_other_plugins_is_read() {
        let good = || {
            let mut all = good();
            all["functions"]["nothing"] = json!({ "example": null });
            all["api"] = json!({ "products": { "reads": "greet", "changes": "nothing", "needs": "edit_posts" } });
            all["times"] = json!({
                "often": { "function": "nothing", "every": 15 }, "nightly": { "function": "nothing", "at": "03:30" },
            });
            all["offers"] = json!({ "ways": { "name": { "en": "Ways to pay", "nb": "Betalingsmåter" } } });
            all["hooks"] = json!({ "shop:shipping": { "function": "greet" } });
            all["api"]["cart"] = json!({ "reads": "greet", "open": true });
            all["hears"] = json!({ "paid": { "name": { "en": "Paid", "nb": "Betalt" }, "function": "greet" } });
            all["tells"] = json!(["shop:payment"]);
            all
        };
        let manifest = read(&good()).unwrap();
        assert_eq!(manifest.api["products"].reads.as_deref(), Some("greet"));
        assert_eq!((manifest.times["often"].every, manifest.times["often"].at), (15, None));
        assert_eq!(
            (manifest.times["nightly"].every, manifest.times["nightly"].at),
            (1440, Some(210))
        );
        assert_eq!(manifest.offers["ways"].in_language("nb"), "Betalingsmåter");
        assert_eq!(manifest.answers["shop:shipping"].function, "greet");
        assert!(manifest.hooks.is_empty());
        assert_eq!(manifest.api["cart"].needs, None);
        assert_eq!(manifest.hears["paid"].function, "greet");
        assert!(manifest.tells.contains("shop:payment"));
        for (at, value) in [
            ("/api/products", json!({})),
            ("/api/products/reads", json!("missing")),
            ("/api/products/needs", json!("everything")),
            ("/api/cart/needs", json!("edit_posts")),
            ("/hears/paid/function", json!("missing")),
            ("/tells", json!(["shop"])),
            ("/tells", json!(["garden-notes:own"])),
            ("/times/often/every", json!(4)),
            ("/times/often/function", json!("missing")),
            ("/times/nightly/at", json!("24:00")),
            ("/times/nightly", json!({ "function": "nothing" })),
            (
                "/times/nightly",
                json!({ "function": "nothing", "at": "03:30", "every": 90 }),
            ),
            ("/offers", json!({ "Ways": { "name": "Ways" } })),
            ("/hooks", json!({ "shop:shipping": { "function": "missing" } })),
            ("/hooks", json!({ "garden-notes:own": { "function": "greet" } })),
        ] {
            let mut all = good();
            match all.pointer_mut(at) {
                Some(place) => *place = value.clone(),
                None => all["api"]["cart"]["needs"] = value.clone(),
            }
            assert!(read(&all).is_err(), "{at}: {value}");
        }
    }

    #[test]
    fn a_table_that_no_database_can_have_is_refused() {
        for (at, value) in [
            ("/lists/columns", json!({})),
            ("/lists/columns", json!({ "id": { "kind": "text" } })),
            ("/lists/columns", json!({ "a b": { "kind": "text" } })),
            ("/people/columns/list/of", json!("nothing")),
            ("/people/columns/email/of", json!("lists")),
            ("/people/columns/email/kind", json!("number")),
            ("/people/unique/0", json!(["name"])),
            ("/people/index/0", json!([])),
        ] {
            let mut all = mail();
            match all["tables"].pointer_mut(at) {
                Some(place) => *place = value,
                None => all["tables"]["people"]["columns"]["email"]["of"] = value,
            }
            assert!(matches!(read(&all), Err(Wrong::Manifest(_))), "{at}");
        }
    }

    #[test]
    fn elements_keep_their_order() {
        let mut all = good();
        all["elements"] = json!({ "HERE": {} });
        let file = |elements: &str| all.to_string().replace(r#"{"HERE":{}}"#, elements);
        let read = |elements: &str| Manifest::read(file(elements).as_bytes(), "9.0.0".parse().unwrap());
        let manifest = read(r#"{"form":{},"question":{},"check":{}}"#).unwrap();
        assert_eq!(
            manifest.elements.keys().collect::<Vec<_>>(),
            ["form", "question", "check"]
        );
        assert!(read(r#"{"form":{},"form":{}}"#).is_err());
    }

    #[test]
    fn a_table_only_gets_more() {
        let old = read(&mail()).unwrap().tables.remove("people").unwrap();
        let grown = |change: fn(&mut Table)| {
            let (mut kept, mut new) = (old.clone(), old.clone());
            change(&mut new);
            kept.grow(&new).map(|()| kept)
        };
        // What a new version doesn't have stays, for the old one.
        let kept = grown(|new| {
            let column = Column {
                kind: ColumnKind::Number,
                of: None,
                required: false,
                person: false,
                name: None,
            };
            let old = std::mem::take(&mut new.columns);
            let old = old.iter().filter(|(name, _)| *name != "list");
            let old = old.map(|(name, column)| (name.clone(), column.clone()));
            new.columns = [("age".to_owned(), column)].into_iter().chain(old).collect();
        });
        // The order is that of the new one.
        assert_eq!(
            kept.unwrap().columns.keys().collect::<Vec<_>>(),
            ["age", "email", "list"]
        );
        // Also what must be unique: an older one doesn't take that away, and then goes on without it.
        let named = grown(|new| new.name = serde_json::from_value(json!({ "en": "People", "nb": "Folk" })).unwrap());
        assert_eq!(named.unwrap().name.unwrap().in_language("nb"), "Folk");
        let kept = grown(|new| new.unique.clear()).unwrap();
        assert_eq!(kept.unique, old.unique);
        assert!(
            grown(|new| {
                let all = new.columns.iter().map(|(name, column)| {
                    let kind = if name == "email" {
                        ColumnKind::LongText
                    } else {
                        column.kind
                    };
                    (name.clone(), Column { kind, ..column.clone() })
                });
                new.columns = all.collect();
            })
            .is_err()
        );
        assert!(grown(|new| new.unique.push(vec!["email".into()])).is_err());
        // Nor whom a row is about: the rows that are there couldn't be found for that person any more.
        assert!(
            grown(|new| {
                let all = new.columns.iter();
                let all = all.map(|(name, column)| {
                    (
                        name.clone(),
                        Column {
                            person: !column.person,
                            ..column.clone()
                        },
                    )
                });
                new.columns = all.collect();
            })
            .is_err()
        );
    }

    fn whole() -> Value {
        let mut all = good();
        all["elements"] = json!({ "newest": { "function": "greet", "keeps": 60 }, "ribbon": {} });
        all["addresses"] = json!({ "send": { "function": "greet", "takes": "form" } });
        all["pages"] = json!([{
            "key": "notes", "name": { "en": "Notes", "nb": "Notater" }, "icon": "inbox", "function": "greet",
            "actions": { "delete": "greet" },
        }]);
        all["tools"] = json!({ "find": {
            "description": "Find notes.", "function": "greet", "needs": "edit_posts",
            "input": { "word": { "type": "string", "required": true }, "most": { "type": "integer" },
                       "order": { "type": "string", "choices": ["new", "old"] } },
        } });
        all
    }

    #[test]
    fn what_it_brings_is_read() {
        let manifest = read(&whole()).unwrap();
        assert_eq!(manifest.elements["newest"].keeps, Some(60));
        assert_eq!(manifest.elements["ribbon"], Brought::default());
        assert_eq!(
            (manifest.pages[0].needs.as_str(), manifest.pages.len()),
            ("manage_options", 1)
        );
        let tool = &manifest.tools["find"];
        let schema = tool.schema();
        assert_eq!(schema["required"], json!(["word"]));
        assert_eq!(schema["properties"]["order"]["enum"], json!(["new", "old"]));
        let check = |given: Value| tool.check(given.as_object().unwrap());
        assert_eq!(check(json!({ "word": "a", "most": 3, "order": "old" })), Ok(()));
        for wrong in [
            json!({}),
            json!({ "word": 3 }),
            json!({ "word": "a", "most": "3" }),
            json!({ "word": "a", "order": "other" }),
            json!({ "word": "a", "more": 1 }),
        ] {
            assert!(check(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn what_it_brings_must_be_whole() {
        for (at, value) in [
            ("/elements/newest/function", json!("nothing")),
            ("/elements/newest/keeps", json!(0)),
            ("/elements/newest/each_visitor", json!(true)),
            ("/elements/ribbon/keeps", json!(5)),
            ("/elements/Rib bon", json!({})),
            ("/addresses/send/function", json!("nothing")),
            ("/addresses/send/takes", json!("anything")),
            ("/addresses/send/headers", json!(["x-signature"])),
            (
                "/addresses/call",
                json!({ "function": "greet", "takes": "call", "headers": ["cookie"] }),
            ),
            (
                "/addresses/call",
                json!({ "function": "greet", "takes": "call", "headers": ["proxy-authorization"] }),
            ),
            (
                "/addresses/call",
                json!({ "function": "greet", "takes": "call", "headers": ["X-Signature"] }),
            ),
            ("/addresses/..", json!({ "function": "greet", "takes": "form" })),
            ("/pages/0/function", json!("nothing")),
            ("/pages/0/key", json!("a b")),
            ("/pages/0/actions/delete", json!("nothing")),
            ("/tools/find/function", json!("nothing")),
            ("/tools/find/description", json!("two\nlines")),
            ("/tools/find/input/most/choices", json!(["1"])),
        ] {
            let mut all = whole();
            let (parent, name) = at.rsplit_once('/').unwrap();
            all.pointer_mut(parent).unwrap()[name] = value;
            assert!(matches!(read(&all), Err(Wrong::Manifest(_))), "{at}");
        }
        for (at, value) in [("/pages/0", "everything"), ("/tools/find", "everything")] {
            let mut all = whole();
            all.pointer_mut(at).unwrap()["needs"] = json!(value);
            assert!(matches!(read(&all), Err(Wrong::Newer(_))), "{at}");
        }
    }

    #[test]
    fn a_content_type_is_read_in_every_language() {
        let mut all = good();
        all["types"] = json!({ "product": {
            "name": { "en": "Products", "nb": "Produkter" }, "icon": "package", "saves": "greet",
            "fields": [
                { "name": "price", "type": "number", "label": { "en": "Price", "nb": "Pris" } },
                { "name": "kind", "type": "select", "label": "Kind", "choices": [
                    { "value": "simple", "label": { "en": "Simple", "nb": "Enkelt" } },
                    { "value": "other", "label": "Other" },
                ] },
            ],
            "sections": [{ "key": "general", "name": { "en": "General", "nb": "Generelt" }, "fields": ["price"] }],
            "panel": { "name": { "en": "Stock", "nb": "Lager" }, "function": "greet", "actions": { "add": "greet" } },
        } });
        let manifest = read(&all).unwrap();
        let ty = &manifest.types["product"];
        assert_eq!(ty.sections[0].name.in_language("nb"), "Generelt");
        let label = |tag: &str| ty.fields(tag).get("price").unwrap().label.clone();
        assert_eq!([label("nb"), label("en"), label("de")], ["Pris", "Price", "Price"]);
        let nb = ty.fields("nb").get("kind").unwrap().to_json();
        assert_eq!(nb["choices"][0]["label"], "Enkelt");
        for (at, value) in [
            ("/fields/0/label", json!({ "nb": "Pris" })),
            ("/fields/0/name", json!("kind")),
            ("/fields/0/name", json!("content")),
            ("/fields/0/type", json!("money")),
            ("/fields/1/choices/0/label", json!({ "en": "Simple", "nb": "" })),
            ("/saves", json!("nothing")),
            ("/panel", json!({ "name": "Stock", "function": "nothing" })),
            (
                "/panel",
                json!({ "name": "Stock", "function": "greet", "actions": { "add": "nothing" } }),
            ),
            ("/sections/0/fields", json!(["other"])),
        ] {
            let mut all = all.clone();
            *all.pointer_mut(&format!("/types/product{at}")).unwrap() = value;
            assert!(matches!(read(&all), Err(Wrong::Manifest(_))), "{at}");
        }
        for name in ["post", "_template", "Product", "a-name-that-is-too-long"] {
            let mut all = all.clone();
            let ty = all["types"]["product"].take();
            all["types"] = json!({ name: ty });
            assert!(matches!(read(&all), Err(Wrong::Manifest(_))), "{name}");
        }
    }

    #[test]
    fn what_this_version_does_not_know_is_refused_and_not_left_out() {
        for (field, value) in [
            ("format", json!(2)),
            ("componentor", json!("0.5.0")),
            ("permissions", json!(["read-everything"])),
            ("permissions", json!(["read-users:all"])),
            ("permissions", json!(["read-published"])),
            ("permissions", json!(["read-published:_template"])),
            ("panels", json!([])),
            ("settings", json!([{ "key": "a", "label": "A", "kind": "color" }])),
            ("hooks", json!({ "the_price": { "function": "prices" } })),
        ] {
            assert!(
                matches!(with(field, value.clone()), Err(Wrong::Newer(_))),
                "{field} {value}"
            );
        }
    }

    #[test]
    fn what_is_wrong_is_refused() {
        let long = "a".repeat(2_000);
        for (field, value) in [
            ("format", json!(0)),
            ("format", Value::Null),
            ("slug", json!("../email")),
            ("slug", json!("Email")),
            ("slug", json!("")),
            ("name", json!("")),
            ("name", json!({ "nb": "Hage" })),
            ("name", json!("two\nlines")),
            ("name", json!("read\u{202e}backwards")),
            ("description", json!(long)),
            ("version", json!("1")),
            ("author", json!(" ")),
            ("functions", json!({ "greet": {} })),
            ("hooks", json!({ "the_title": {} })),
            ("hooks", json!({ "the_title": { "function": "" } })),
            (
                "hooks",
                json!({ "the_title": { "function": "titles", "order": "first" } }),
            ),
        ] {
            assert!(
                matches!(with(field, value.clone()), Err(Wrong::Manifest(_))),
                "{field} {value}"
            );
        }
        assert!(Manifest::read(b"no json", "0.4.0".parse().unwrap()).is_err());
    }
}
