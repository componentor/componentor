//! A stand-in for the site, to test a plugin without one. Its tables are in memory, and nothing goes out.
//!
//! ```
//! use componentor_plugin_sdk::tables::{Changes, table};
//! use componentor_plugin_sdk::testing::Site;
//! use componentor_plugin_sdk::{Error, now};
//!
//! fn note(text: String) -> Result<u64, Error> {
//!     let now = now()?;
//!     Changes::new().insert("notes", |row| row.set("text", text).set("at", now)).make()?;
//!     table("notes").count()
//! }
//!
//! // In a plugin this is include_str!("../plugin.json").
//! let manifest = r#"{ "tables": { "notes": { "columns": {
//!     "text": { "kind": "text" }, "at": { "kind": "time" } } } } }"#;
//! let site = Site::new(manifest).at(1_798_000_000_000);
//! assert_eq!(site.run(|| note("Hello".to_owned())), Ok(1));
//! assert_eq!(site.rows("notes")[0]["text"], "Hello");
//! ```
//!
//! It says no where the site does: for a permission that isn't in `plugin.json`, a table or a column that isn't there, a value
//! that doesn't fit, and a secret for a server that it doesn't belong to. All permissions in `plugin.json` are allowed.
//!
//! What it doesn't have: limits of time and memory, connections to mail servers, and what the site does with an answer. To
//! see those, install the plugin in a site.

mod keeping;
mod writing;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::emails::{Letter, ToPerson};
use crate::entries::{Found, List, Listed, Work, Written};
use crate::network::{Came, NoAnswer, Part, Request, Response, Step, Words};
use crate::offers::Answered;
use crate::tables::{Changes, Groups, Rows};
use crate::users::User;
use crate::webhooks::{Message, Sent};
use keeping::{Described, Keeping};

/// A Monday in December 2026.
const USUALLY_NOW: i64 = 1_797_849_000_000;
/// The site takes no longer answer.
const LONGEST: usize = 1_000_000;

/// The parts of `plugin.json` that the stand-in goes by. `componentor-plugin check` looks at all of it.
#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    permissions: BTreeSet<String>,
    #[serde(default)]
    settings: Vec<Setting>,
    #[serde(default)]
    tables: BTreeMap<String, Described>,
    #[serde(default)]
    functions: BTreeMap<String, Example>,
    #[serde(default)]
    offers: BTreeMap<String, Value>,
    #[serde(default)]
    tells: Vec<String>,
    #[serde(default)]
    types: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct Example {
    #[serde(default)]
    example: Value,
}

#[derive(Deserialize)]
struct Setting {
    key: String,
    kind: String,
    default: Option<String>,
    #[serde(default)]
    when: BTreeMap<String, String>,
    #[serde(default, rename = "for")]
    belongs_to: Vec<String>,
    #[serde(default)]
    checks: bool,
}

type Others = Box<dyn Fn(&Value) -> Vec<Answered>>;
type Hearing = Box<dyn Fn(&Value) -> Result<Value, String>>;
type Answering = Box<dyn Fn(&Request) -> Result<Response, NoAnswer>>;

struct Inside {
    manifest: Manifest,
    settings: BTreeMap<String, String>,
    secrets: BTreeMap<String, String>,
    now: Cell<i64>,
    tables: RefCell<Keeping>,
    published: BTreeMap<String, Vec<Listed>>,
    entries: RefCell<Vec<Written>>,
    /// How many rows it has given an id.
    rows: Cell<u32>,
    users: Vec<User>,
    servers: BTreeMap<String, Answering>,
    requests: RefCell<Vec<Request>>,
    can_send: bool,
    letters: RefCell<Vec<Letter>>,
    letters_to: RefCell<Vec<(String, ToPerson)>>,
    told: RefCell<Vec<Message>>,
    is_told: Result<u16, NoAnswer>,
    others: BTreeMap<String, Others>,
    hearing: BTreeMap<String, Hearing>,
    /// How often it has given something that nobody can guess.
    random: Cell<u32>,
    /// Whether functions are only tried, as before a plugin is installed.
    is_a_try: Cell<bool>,
    signed: bool,
}

/// The stand-in. Each one has settings and tables of its own.
pub struct Site(Rc<Inside>);

impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site").finish_non_exhaustive()
    }
}

thread_local! {
    static NOW: RefCell<Option<Rc<Inside>>> = const { RefCell::new(None) };
}

/// The answer to a question, from the stand-in that runs in this thread.
pub(crate) fn answer(question: &[u8]) -> Vec<u8> {
    let site = NOW.with_borrow(Clone::clone);
    let answer = site.map_or_else(
        || Err("there is no site to ask here".to_owned()),
        |site| site.answer(question),
    );
    let answer = match answer {
        Ok(answer) if answer.to_string().len() > LONGEST => {
            json!({ "error": "the answer is too long for a plugin. Ask for less" })
        }
        Ok(answer) => json!({ "ok": answer }),
        Err(why) => json!({ "error": why }),
    };
    answer.to_string().into_bytes()
}

impl Site {
    /// A site with this `plugin.json`, where nobody has chosen anything yet.
    ///
    /// # Panics
    ///
    /// When it can't be read.
    #[must_use]
    pub fn new(manifest: &str) -> Self {
        let manifest: Manifest =
            serde_json::from_str(manifest).unwrap_or_else(|error| panic!("plugin.json can't be read: {error}"));
        Self(Rc::new(Inside {
            tables: RefCell::new(Keeping::new(manifest.tables.clone())),
            manifest,
            settings: BTreeMap::new(),
            secrets: BTreeMap::new(),
            now: Cell::new(USUALLY_NOW),
            published: BTreeMap::new(),
            entries: RefCell::default(),
            rows: Cell::new(0),
            users: Vec::new(),
            servers: BTreeMap::new(),
            requests: RefCell::default(),
            can_send: true,
            letters: RefCell::default(),
            letters_to: RefCell::default(),
            told: RefCell::default(),
            is_told: Ok(200),
            others: BTreeMap::new(),
            hearing: BTreeMap::new(),
            random: Cell::new(0),
            is_a_try: Cell::new(false),
            signed: false,
        }))
    }

    /// Try every function with its `example`, as the site does before it installs the plugin. `call_by_name` is what
    /// [`plugin!`](crate::plugin) makes for tests.
    ///
    /// # Panics
    ///
    /// When one fails, or `plugin.json` has a name that the plugin doesn't.
    pub fn try_examples(&self, call_by_name: impl Fn(&str, Value) -> Option<Result<Vec<u8>, crate::Error>>) {
        for (name, about) in &self.0.manifest.functions {
            let example = about.example.clone();
            self.0.is_a_try.set(true);
            let answer = self.run(|| call_by_name(name, example));
            self.0.is_a_try.set(false);
            match answer {
                Some(Ok(_)) => {}
                Some(Err(why)) => panic!("the example of `{name}` fails: {why}"),
                None => panic!("the plugin has no function `{name}`"),
            }
        }
    }

    /// Nobody else has it before it runs.
    fn inside(&mut self) -> &mut Inside {
        Rc::get_mut(&mut self.0).expect("the site is changed while a function of the plugin runs")
    }

    fn kind(&self, key: &str) -> &str {
        let setting = self.0.manifest.settings.iter().find(|one| one.key == key);
        setting.map_or_else(|| panic!("plugin.json has no setting `{key}`"), |one| &one.kind)
    }

    /// The owner chooses this for a setting. For one of the kind `page` it's the id of a page in [`published`](Self::published).
    ///
    /// # Panics
    ///
    /// When `plugin.json` has no such setting, or it's a secret.
    #[must_use]
    pub fn setting(mut self, key: &str, value: &str) -> Self {
        assert_ne!(self.kind(key), "secret", "`{key}` is a secret");
        self.inside().settings.insert(key.to_owned(), value.to_owned());
        self
    }

    /// The owner types this secret.
    ///
    /// # Panics
    ///
    /// When `plugin.json` has no such setting, or it isn't a secret.
    #[must_use]
    pub fn secret(mut self, key: &str, value: &str) -> Self {
        assert_eq!(self.kind(key), "secret", "`{key}` isn't a secret");
        self.inside().secrets.insert(key.to_owned(), value.to_owned());
        self
    }

    /// The clock shows this, in milliseconds since 1970. It stands still.
    #[must_use]
    pub fn at(self, millis: i64) -> Self {
        self.0.now.set(millis);
        self
    }

    /// Put the clock forward.
    pub fn wait(&self, millis: i64) {
        self.0.now.set(self.0.now.get() + millis);
    }

    /// These entries of this type are published. Give the newest first.
    #[must_use]
    pub fn published(mut self, ty: &str, entries: impl IntoIterator<Item = Listed>) -> Self {
        let all = entries.into_iter().collect();
        self.inside().published.insert(ty.to_owned(), all);
        self
    }

    /// These entries are there, for a plugin that may write them. Somebody uses it all the time here. They may do everything with
    /// an entry, or only what its `allowed` says when there is something in it.
    #[must_use]
    pub fn with_entries(self, entries: impl IntoIterator<Item = Written>) -> Self {
        let entries = entries.into_iter().map(|mut entry| {
            if entry.allowed.is_empty() {
                entry.allowed = everything();
            }
            entry
        });
        self.0.entries.borrow_mut().extend(entries);
        self
    }

    /// All entries that the plugin can write, as they are now.
    #[must_use]
    pub fn entries(&self) -> Vec<Written> {
        self.0.entries.borrow().clone()
    }

    /// The site has these users.
    #[must_use]
    pub fn users(mut self, users: impl IntoIterator<Item = User>) -> Self {
        self.inside().users = users.into_iter().collect();
        self
    }

    /// The other server with this name answers like this. The function gets the request as the plugin wrote it, so a secret in it
    /// is only named. A server that nothing is said about can't be reached.
    #[must_use]
    pub fn server(mut self, host: &str, answers: impl Fn(&Request) -> Result<Response, NoAnswer> + 'static) -> Self {
        self.inside().servers.insert(host.to_owned(), Box::new(answers));
        self
    }

    /// Other plugins answer like this at a hook that the plugin offers.
    #[must_use]
    pub fn others(mut self, hook: &str, answer: impl Fn(&Value) -> Vec<Answered> + 'static) -> Self {
        self.inside().others.insert(hook.to_owned(), Box::new(answer));
        self
    }

    /// The other plugin is there and hears this, such as `shop:payment`. Nobody does otherwise.
    #[must_use]
    pub fn hears(mut self, what: &str, answer: impl Fn(&Value) -> Result<Value, String> + 'static) -> Self {
        self.inside().hearing.insert(what.to_owned(), Box::new(answer));
        self
    }

    /// No plugin that sends emails is set up on this site.
    #[must_use]
    pub fn without_email(mut self) -> Self {
        self.inside().can_send = false;
        self
    }

    /// What every address answers that is told something. It's 200 otherwise.
    #[must_use]
    pub fn when_told(mut self, answer: Result<u16, NoAnswer>) -> Self {
        self.inside().is_told = answer;
        self
    }

    /// Whether signatures are right. They're all wrong otherwise. The stand-in doesn't check them.
    #[must_use]
    pub fn signed(mut self, right: bool) -> Self {
        self.inside().signed = right;
        self
    }

    /// Run something with this site, such as a function of the plugin. Everything that it asks is answered from here.
    pub fn run<T>(&self, run: impl FnOnce() -> T) -> T {
        /// Also when a test fails.
        struct Back(Option<Rc<Inside>>);
        impl Drop for Back {
            fn drop(&mut self) {
                NOW.set(self.0.take());
            }
        }
        let _back = Back(NOW.replace(Some(Rc::clone(&self.0))));
        run()
    }

    /// Everything in a table, the oldest first.
    ///
    /// # Panics
    ///
    /// When `plugin.json` has no such table.
    #[must_use]
    pub fn rows(&self, table: &str) -> Vec<Value> {
        let tables = self.0.tables.borrow();
        let rows = tables.everything(table).unwrap_or_else(|why| panic!("{why}"));
        rows.iter().cloned().map(Value::Object).collect()
    }

    /// The emails to the owner so far.
    #[must_use]
    pub fn letters(&self) -> Vec<Letter> {
        self.0.letters.borrow().clone()
    }

    /// The emails to people so far, each with the address that it went to.
    #[must_use]
    pub fn letters_to(&self) -> Vec<(String, ToPerson)> {
        self.0.letters_to.borrow().clone()
    }

    /// What other systems were told so far, each once for all its addresses.
    #[must_use]
    pub fn told(&self) -> Vec<Message> {
        self.0.told.borrow().clone()
    }

    /// The requests to other servers so far, also to those that can't be reached.
    #[must_use]
    pub fn requests(&self) -> Vec<Request> {
        self.0.requests.borrow().clone()
    }
}

/// The same questions as in `plugins/questions.rs` of the server, which are the ones that count.
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "kebab-case", deny_unknown_fields)]
enum Question {
    Published {
        #[serde(rename = "type")]
        ty: String,
        language: Option<String>,
        limit: Option<usize>,
        after: Option<String>,
    },
    Entries {
        #[serde(rename = "type")]
        ty: String,
        work: Work,
    },
    Users {},
    Now {},
    Settings {},
    Pages {
        language: String,
    },
    Secret {
        key: String,
    },
    Request {
        request: Request,
    },
    MailServer {
        #[allow(dead_code)] // Only so that a wrong one is said.
        step: Step,
    },
    Email {
        letter: Letter,
    },
    EmailToPerson {
        letter: ToPerson,
    },
    Webhook {
        message: Message,
    },
    Others {
        hook: String,
        about: Value,
        only: Option<String>,
    },
    Tell {
        what: String,
        about: Value,
    },
    Site {},
    Random {},
    SignedWith {
        key: String,
        #[allow(dead_code)]
        text: String,
        #[allow(dead_code)]
        signature: String,
    },
    Signed {
        #[allow(dead_code)]
        public_key: String,
        #[allow(dead_code)]
        text: String,
        #[allow(dead_code)]
        signature: String,
    },
    Rows {
        rows: Rows,
    },
    Count {
        rows: Rows,
    },
    Sum {
        rows: Rows,
        column: String,
    },
    Groups {
        rows: Rows,
        groups: Groups,
    },
    Change {
        changes: Changes,
    },
}

fn json(answer: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(answer).map_err(|error| error.to_string())
}

impl Inside {
    fn answer(&self, question: &[u8]) -> Result<Value, String> {
        let question = serde_json::from_slice(question)
            .map_err(|error| format!("the site doesn't know this question: {error}"))?;
        match question {
            Question::Published {
                ty,
                language,
                limit,
                after,
            } => {
                self.check(&format!("read-published:{ty}"))?;
                json(self.newest(&ty, language.as_deref(), limit, after.as_deref())?)
            }
            Question::Entries { ty, work } => {
                self.check(&format!("write-entries:{ty}"))?;
                // Nobody uses the plugin then, so the site makes one up.
                if self.is_a_try.get() {
                    return match work {
                        Work::Find(_) => json(Found::default()),
                        _ => json(Written {
                            id: "0".to_owned(),
                            group: "0".to_owned(),
                            ty,
                            language: "en".to_owned(),
                            status: "draft".to_owned(),
                            allowed: everything(),
                            ..Written::default()
                        }),
                    };
                }
                self.work(&ty, work)
            }
            Question::Users {} => {
                self.check("read-users")?;
                Ok(json!({ "users": self.users }))
            }
            Question::Now {} => Ok(self.now.get().into()),
            Question::Settings {} => {
                let now = self.settings();
                let secrets = self.manifest.settings.iter();
                let secrets = secrets.filter(|one| self.secrets.contains_key(&one.key) && counts(one, &now));
                let secrets: Vec<_> = secrets.map(|one| &one.key).collect();
                Ok(json!({ "values": now, "secrets": secrets }))
            }
            Question::Pages { language } => {
                let now = self.settings();
                let all = self.published.get("page").map(Vec::as_slice).unwrap_or_default();
                let pages = self.manifest.settings.iter().filter(|one| one.kind == "page");
                let pages = pages.filter_map(|one| {
                    let versions = || all.iter().filter(|page| now.get(&one.key) == Some(&page.id));
                    let page = versions().find(|page| page.language == language);
                    Some((&one.key, &page.or_else(|| versions().next())?.address))
                });
                json(pages.collect::<BTreeMap<_, _>>())
            }
            Question::Secret { key } => {
                self.check(&format!("read-secret:{key}"))?;
                self.secret(&key, None).map(Value::from)
            }
            Question::Request { request } => self.request(request),
            Question::MailServer { .. } => Err("the stand-in has no mail servers".to_owned()),
            Question::Email { letter } => self.email(letter),
            Question::EmailToPerson { letter } => self.email_to(letter),
            Question::Webhook { message } => self.tell(message),
            Question::Others { hook, about, only } => {
                if !self.manifest.offers.contains_key(&hook) {
                    return Err(format!("`offers` has no hook `{}`", hook.escape_debug()));
                }
                let mut all = self.others.get(&hook).map(|answer| answer(&about)).unwrap_or_default();
                all.retain(|one| only.as_ref().is_none_or(|only| one.plugin == *only));
                json(all)
            }
            Question::Tell { what, about } => {
                if !self.manifest.tells.contains(&what) {
                    return Err(format!("`tells` doesn't have `{}`", what.escape_debug()));
                }
                let plugin = what.split(':').next().unwrap_or_default().to_owned();
                let said = self.hearing.get(&what).map(|answer| answer(&about));
                json(said.map(|said| Answered {
                    name: plugin.clone(),
                    plugin,
                    said,
                }))
            }
            Question::Site {} => {
                Ok(json!({ "name": "The stall", "address": "https://stall.example", "language": "en" }))
            }
            Question::Random {} => {
                let number = self.random.get() + 1;
                self.random.set(number);
                Ok(format!("{number:032x}{number:032x}").into())
            }
            Question::SignedWith { key, .. } => {
                let checks = self.manifest.settings.iter().any(|one| one.key == key && one.checks);
                if !checks {
                    return Err(format!("no secret `{}` has `checks`", key.escape_debug()));
                }
                self.secret(&key, None).map(|_| self.signed.into())
            }
            Question::Signed { .. } => Ok(self.signed.into()),
            Question::Rows { rows } => self.tables.borrow().rows(&rows).map(Value::from),
            Question::Count { rows } => self.tables.borrow().count(&rows).map(Value::from),
            Question::Sum { rows, column } => self.tables.borrow().sum(&rows, &column).map(Value::from),
            Question::Groups { rows, groups } => json(self.tables.borrow().groups(&rows, &groups)?),
            Question::Change { changes } => json(self.tables.borrow_mut().change(&changes)?),
        }
    }

    fn check(&self, permission: &str) -> Result<(), String> {
        let is_allowed = self.manifest.permissions.contains(permission);
        is_allowed
            .then_some(())
            .ok_or_else(|| format!("the plugin isn't allowed `{permission}`"))
    }

    fn settings(&self) -> BTreeMap<String, String> {
        let mut now = BTreeMap::new();
        for setting in self.manifest.settings.iter().filter(|one| one.kind != "secret") {
            let value = self.settings.get(&setting.key).filter(|value| !value.is_empty());
            if let Some(value) = value.or(setting.default.as_ref())
                && counts(setting, &now)
            {
                now.insert(setting.key.clone(), value.clone());
            }
        }
        now
    }

    fn secret(&self, key: &str, place: Option<&str>) -> Result<String, String> {
        let mut secrets = self.manifest.settings.iter().filter(|one| one.kind == "secret");
        let setting = secrets.find(|one| one.key == key);
        let setting = setting.ok_or_else(|| format!("there is no secret `{key}`"))?;
        let secret = self.secrets.get(key).filter(|_| counts(setting, &self.settings()));
        let secret = secret.ok_or_else(|| format!("nobody has typed the secret `{key}`"))?;
        if let Some(place) = place
            && !setting.belongs_to.contains(&format!("network:{place}"))
        {
            return Err(format!("the secret `{key}` isn't for `{place}`"));
        }
        Ok(secret.clone())
    }

    fn secrets_fit(&self, words: &Words, host: &str) -> Result<(), String> {
        words.0.iter().try_for_each(|part| match part {
            Part::Text(_) => Ok(()),
            Part::Secret { secret } => self.secret(secret, Some(host)).map(|_| ()),
            Part::Base64 { base64 } => self.secrets_fit(base64, host),
        })
    }

    fn request(&self, request: Request) -> Result<Value, String> {
        let host = &request.host;
        self.check(&format!("network:{host}"))?;
        let words = request.query.iter().chain(&request.headers).map(|(_, words)| words);
        words
            .chain(&request.body)
            .try_for_each(|words| self.secrets_fit(words, host))?;
        let answers = self.servers.get(host);
        let came = answers.map_or(Err(NoAnswer::Unreachable), |answers| answers(&request));
        self.requests.borrow_mut().push(request);
        json(match came {
            Ok(answer) => Came::Answer(answer),
            Err(why) => Came::None(why),
        })
    }

    fn email(&self, letter: Letter) -> Result<Value, String> {
        self.check(&format!("send-email:{}", letter.to))?;
        can_be_sent(&letter.subject, &letter.text)?;
        let goes = self.can_send && self.settings().get(&letter.to).is_some_and(|to| to.contains('@'));
        if goes {
            self.letters.borrow_mut().push(letter);
        }
        Ok(goes.into())
    }

    fn email_to(&self, letter: ToPerson) -> Result<Value, String> {
        self.check(&format!("email-people:{}", letter.table))?;
        can_be_sent(&letter.subject, &letter.text)?;
        let to = self
            .tables
            .borrow()
            .person(&letter.table, &letter.row, &letter.column)?;
        let to = to.filter(|to| self.can_send && to.contains('@'));
        let goes = to.is_some();
        self.letters_to.borrow_mut().extend(to.map(|to| (to, letter)));
        Ok(goes.into())
    }

    fn tell(&self, message: Message) -> Result<Value, String> {
        self.check(&format!("webhook:{}", message.to))?;
        let settings = self.settings();
        let all = settings.get(&message.to).map_or("", String::as_str).split_whitespace();
        let all = all.filter(|one| message.only.as_ref().is_none_or(|only| only == one));
        let sent = all.map(|address| Sent {
            address: address.to_owned(),
            status: self.is_told,
        });
        let sent: Vec<_> = sent.collect();
        self.told.borrow_mut().push(message);
        json(sent)
    }

    /// Rows and pictures are as on the site. The checks of the fields only the site knows.
    fn work(&self, ty: &str, work: Work) -> Result<Value, String> {
        let mut all = self.entries.borrow_mut();
        let new = all.len() + 1;
        let fields = self.manifest.types.get(ty).map_or(&Value::Null, |ty| &ty["fields"]);
        let new_id = &mut || {
            self.rows.set(self.rows.get() + 1);
            format!("row{:07}", self.rows.get())
        };
        let place = |id: &str| {
            let place = all.iter().position(|one| one.id == id && one.ty == ty);
            place.ok_or_else(|| "it doesn't exist, or you may not see it".to_owned())
        };
        let allowed = |id: &str, action: &str| {
            let place = place(id)?;
            let is_allowed = all[place].may(action);
            is_allowed
                .then_some(place)
                .ok_or_else(|| format!("you may not {action} this"))
        };
        let (place, status) = match work {
            Work::Find(wanted) => {
                let fits = |one: &&Written| {
                    let is_in = |search: &String| one.title.to_lowercase().contains(&search.to_lowercase());
                    one.ty == ty
                        && wanted.search.as_ref().is_none_or(is_in)
                        && wanted.status.as_ref().is_none_or(|status| *status == one.status)
                        && wanted
                            .language
                            .as_ref()
                            .is_none_or(|language| *language == one.language)
                };
                let entries = all.iter().filter(fits).cloned().collect();
                return json(Found { entries, next: None });
            }
            Work::Get(id) => (place(&id)?, None),
            Work::Create(new_one) => {
                let id = format!("entry-{new}");
                all.push(Written {
                    group: id.clone(),
                    id,
                    ty: ty.to_owned(),
                    language: new_one.language.unwrap_or_else(|| "en".to_owned()),
                    version: "1".to_owned(),
                    status: "draft".to_owned(),
                    title: new_one.title,
                    slug: new_one.slug.unwrap_or_default(),
                    parent: new_one.parent,
                    fields: writing::tidy(fields, &new_one.fields, new_id),
                    allowed: everything(),
                    ..Written::default()
                });
                (new - 1, None)
            }
            Work::Edit(id, version, edits) => {
                let place = allowed(&id, "edit")?;
                let one = &mut all[place];
                if one.version != version {
                    return Err("somebody has changed it since".to_owned());
                }
                for edit in &edits {
                    let text = |name: &str| edit[name].as_str().unwrap_or_default().to_owned();
                    match edit["do"].as_str() {
                        Some("set_title") => one.title = text("title"),
                        Some("set_slug") => one.slug = text("slug"),
                        Some("set_parent") => one.parent = edit["parent"].as_str().map(str::to_owned),
                        _ => writing::edit(fields, &mut one.fields, edit, new_id)?,
                    }
                }
                one.has_changes = one.status == "publish";
                one.version = format!("{version}'");
                (place, None)
            }
            Work::Publish(id, _) => (allowed(&id, "publish")?, Some("publish")),
            Work::Unpublish(id) => (allowed(&id, "unpublish")?, Some("draft")),
            Work::Trash(id) => (allowed(&id, "trash")?, Some("trash")),
        };
        if let Some(status) = status {
            status.clone_into(&mut all[place].status);
            all[place].has_changes = false;
        }
        json(&all[place])
    }

    fn newest(
        &self,
        ty: &str,
        language: Option<&str>,
        limit: Option<usize>,
        after: Option<&str>,
    ) -> Result<List, String> {
        let all = self.published.get(ty).map(Vec::as_slice).unwrap_or_default();
        // The first one says what the main language is.
        let language = language.or_else(|| all.first().map(|one| one.language.as_str()));
        let mut all: Vec<_> = all
            .iter()
            .filter(|one| Some(one.language.as_str()) == language)
            .cloned()
            .collect();
        if let Some(after) = after {
            let place = all.iter().position(|one| one.id == after);
            let place = place.ok_or("`after` isn't a place in the list")?;
            all.drain(..=place);
        }
        let limit = limit.unwrap_or(20).clamp(1, 50);
        let older = (all.len() > limit).then(|| all[limit - 1].id.clone());
        all.truncate(limit);
        Ok(List { entries: all, older })
    }
}

fn can_be_sent(subject: &str, text: &str) -> Result<(), String> {
    if subject.trim().is_empty() || subject.contains(char::is_control) || subject.chars().count() > 200 {
        return Err("`subject` must be one line of at most 200 characters".to_owned());
    }
    if text.trim().is_empty() || text.len() > 50_000 {
        return Err("`text` must have 1 to 50000 bytes".to_owned());
    }
    Ok(())
}

fn counts(setting: &Setting, now: &BTreeMap<String, String>) -> bool {
    setting.when.iter().all(|(key, value)| now.get(key) == Some(value))
}

/// A row, as a plugin gets it.
type Row = Map<String, Value>;

/// What somebody who may do everything may do with an entry.
fn everything() -> Vec<String> {
    let all = [
        "find",
        "read",
        "history",
        "preview",
        "create",
        "edit",
        "discard",
        "publish",
        "unpublish",
        "trash",
        "restore",
        "delete",
    ];
    all.map(str::to_owned).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{secret, words};
    use crate::settings::{Settings, pages, read_secret};
    use crate::{emails, entries, now, signatures, users};

    const MANIFEST: &str = r#"{
        "permissions": ["network:api.example.com", "send-email:to", "read-published:post", "read-secret:own"],
        "settings": [
            { "key": "way", "label": "Way", "kind": "choice", "default": "a", "choices": [] },
            { "key": "to", "label": "To", "kind": "text" },
            { "key": "about", "label": "About", "kind": "page" },
            { "key": "rules", "label": "Rules", "kind": "page" },
            { "key": "more", "label": "More", "kind": "text", "default": "x", "when": { "way": "b" } },
            { "key": "key", "label": "Key", "kind": "secret", "for": ["network:api.example.com"] },
            { "key": "own", "label": "Own", "kind": "secret" }
        ]
    }"#;

    #[test]
    fn a_page_that_the_owner_has_chosen_is_somewhere() {
        let page = |language: &str, address: &str| entries::Listed {
            id: "7".to_owned(),
            address: address.to_owned(),
            language: language.to_owned(),
            ..entries::Listed::default()
        };
        let site = Site::new(MANIFEST).published("page", [page("en", "/about"), page("nb", "/nb/om")]);
        let site = site.setting("about", "7").setting("rules", "8");
        let about = |language: &str| site.run(|| pages(language)).unwrap();
        assert_eq!(about("nb"), BTreeMap::from([("about".to_owned(), "/nb/om".to_owned())]));
        assert_eq!(about("de")["about"], "/about");
    }

    #[test]
    fn it_has_settings_and_a_clock() {
        let site = Site::new(MANIFEST).secret("own", "abc").at(5);
        let settings = site.run(Settings::read).unwrap();
        assert_eq!(settings.values, BTreeMap::from([("way".to_owned(), "a".to_owned())]));
        assert!(settings.has_secret("own") && !settings.has_secret("key"));
        assert_eq!(site.run(|| read_secret("own")).unwrap(), "abc");
        let no = site.run(|| read_secret("key")).unwrap_err();
        assert_eq!(no.to_string(), "the plugin isn't allowed `read-secret:key`");
        site.wait(3);
        assert_eq!(site.run(now), Ok(8));
        let site = Site::new(MANIFEST).setting("way", "b");
        assert_eq!(site.run(Settings::read).unwrap().get("more"), Some("x"));
        assert_eq!(now().unwrap_err().to_string(), "there is no site to ask here");
    }

    #[test]
    fn other_servers_are_what_the_test_says() {
        let ask = |host: &str| Request::get(host, ["a"]).header("key", words![secret("key")]).send();
        let fine = |_: &Request| {
            Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: "hi".to_owned(),
            })
        };
        let site = Site::new(MANIFEST).server("api.example.com", fine);
        let no = site.run(|| ask("api.example.com")).unwrap_err();
        assert_eq!(no.to_string(), "nobody has typed the secret `key`");
        let site = site.secret("key", "abc");
        assert_eq!(site.run(|| ask("api.example.com")).unwrap().unwrap().body, "hi");
        assert_eq!(site.requests()[0].headers[0].1, words![secret("key")]);
        let no = site.run(|| ask("example.com")).unwrap_err();
        assert_eq!(no.to_string(), "the plugin isn't allowed `network:example.com`");
        let site = Site::new(MANIFEST).secret("key", "abc");
        let none = site.run(|| ask("api.example.com")).unwrap();
        assert_eq!(none, Err(NoAnswer::Unreachable));
    }

    #[test]
    fn emails_go_to_the_owner() {
        let letter = Letter {
            to: "to".to_owned(),
            subject: "Hi".to_owned(),
            text: "Hello".to_owned(),
        };
        let site = Site::new(MANIFEST);
        assert_eq!(site.run(|| emails::send(&letter)), Ok(false));
        let site = site.setting("to", "ann@example.com");
        assert_eq!(site.run(|| emails::send(&letter)), Ok(true));
        assert_eq!(site.letters(), std::slice::from_ref(&letter));
        let site = site.without_email();
        assert_eq!(site.run(|| emails::send(&letter)), Ok(false));
    }

    #[test]
    fn entries_can_be_written() {
        let site = Site::new(r#"{ "permissions": ["write-entries:product"] }"#);
        let products = entries::of("product");
        let bread = entries::New {
            title: "Bread".to_owned(),
            ..entries::New::default()
        };
        let bread = site.run(|| products.create(bread)).unwrap();
        let price = vec![entries::edit::field("price", 40)];
        let now = site.run(|| products.edit(&bread, price.clone())).unwrap();
        assert!(
            site.run(|| products.edit(&bread, price)).is_err(),
            "it was changed since"
        );
        site.run(|| products.publish(&now)).unwrap();
        assert_eq!(
            (&site.entries()[0].fields["price"], site.entries()[0].status.as_str()),
            (&40.into(), "publish")
        );
        assert!(site.run(|| entries::of("post").get(&bread.id)).is_err());
    }

    #[test]
    fn it_has_what_is_published() {
        let one = |id: &str, language: &str| Listed {
            id: id.to_owned(),
            language: language.to_owned(),
            ..Listed::default()
        };
        let site = Site::new(MANIFEST).published("post", [one("c", "en"), one("b", "nb"), one("a", "en")]);
        let list = site.run(|| entries::newest("post").limit(1).get()).unwrap();
        assert_eq!((list.entries[0].id.as_str(), list.older.as_deref()), ("c", Some("c")));
        let list = site.run(|| entries::newest("post").after("c").get()).unwrap();
        assert_eq!((list.entries[0].id.as_str(), list.older), ("a", None));
        assert!(site.run(|| entries::newest("page").get()).is_err());
        assert!(site.run(users::all).is_err());
        assert_eq!(site.run(|| signatures::is_signed("", "", "")), Ok(false));
    }
}
