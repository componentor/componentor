//! What plugins can ask the site, and whether they may (record 0018, Decisions 19 and 20). The plugin's own code is never
//! trusted to check anything.

use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use aws_lc_rs::hmac;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use componentor_accounts::session::hex;
use componentor_core::access::Caller;
use componentor_core::access::roles::LIST_USERS;
use componentor_core::content::language;
use componentor_core::operations::Host as _;
use componentor_core::ports::Rng as _;
use componentor_core::visitors::Visitors;
use componentor_core::{Error, Id, LanguageTag, Timestamp};
use componentor_plugin_host::Site;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::{Manifest, Permission, SettingKind};
use componentor_plugin_sdk::emails::{Letter, ToPerson};
use componentor_plugin_sdk::entries::Work;
use componentor_plugin_sdk::network::{Method, Request, Step};
use componentor_plugin_sdk::tables::{Changes, Groups, Rows};
use componentor_plugin_sdk::webhooks::Message;
use componentor_store_laravel::LaravelStore;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex, OnceCell};

use super::given::Sources;
use super::network::{self, Open};
use super::settings::{self, Given, Kept};
use super::tables::{self, Tables};
use super::{entries, letters, offers, webhooks};
use crate::api::ServerHost;
use crate::changes::SystemRandom;
use crate::connections::addresses::Site as Address;
use crate::http::handlers::visitors::encoded;
use crate::{people, site};

/// So many entries at once, at most.
const MOST: u32 = 50;

/// Every question there is.
#[derive(Debug, Deserialize)]
#[serde(tag = "ask", rename_all = "kebab-case", deny_unknown_fields)]
enum Question {
    /// The newest entries of a type that every visitor can read, in one language.
    Published {
        #[serde(rename = "type")]
        ty: String,
        /// The site's main language otherwise.
        language: Option<String>,
        limit: Option<u32>,
        /// Where the page before this one ended.
        after: Option<String>,
    },
    /// The entries of a type, also what isn't published.
    Entries {
        #[serde(rename = "type")]
        ty: String,
        work: Work,
    },
    /// The names and addresses of the site's users.
    Users {},
    /// The time, in milliseconds since 1970.
    Now {},
    /// What the owner has chosen, and the names of the secrets that are there.
    Settings {},
    /// Where the pages are that the owner has chosen, in this language if they are there.
    Pages {
        language: String,
    },
    /// A secret itself.
    Secret {
        key: String,
    },
    /// Something for a server on the internet.
    Request {
        request: Request,
    },
    /// One step with the owner's mail server.
    MailServer {
        step: Step,
    },
    /// An email to the address in one of its settings.
    Email {
        letter: Letter,
    },
    /// An email to somebody in one of its tables.
    EmailToPerson {
        letter: ToPerson,
    },
    /// Something for the addresses that an administrator has typed.
    Webhook {
        message: Message,
    },
    /// Something for the plugins that answer a hook of this one.
    Others {
        hook: String,
        about: Value,
        /// Only for this one.
        only: Option<String>,
    },
    /// Something that this one tells another, which hears it.
    Tell {
        /// `<plugin>:<name>`.
        what: String,
        about: Value,
    },
    /// What the site is called and where it is, such as for a link in an email.
    Site {},
    /// 64 letters and digits that nobody can guess.
    Random {},
    /// Whether somebody who knows this secret has signed something (HMAC with SHA-256).
    SignedWith {
        key: String,
        text: String,
        /// In hexadecimal.
        signature: String,
    },
    /// Whether somebody has signed something (ECDSA with P-256).
    Signed {
        public_key: String,
        text: String,
        signature: String,
    },
    /// Rows of the plugin's own tables.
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
    /// Rows counted and added up for each day, state or product.
    Groups {
        rows: Rows,
        groups: Groups,
    },
    /// Several changes of its rows as one.
    Change {
        changes: Changes,
    },
}

impl Question {
    /// Each is named here, so that a new one can't be forgotten.
    fn changes_something(&self) -> bool {
        match self {
            Self::Change { .. } | Self::MailServer { .. } | Self::Email { .. }
            | Self::EmailToPerson { .. }
            | Self::Webhook { .. }
            | Self::Tell { .. } => true,
            // Another server can do anything with these. Only this one asks for something and no more.
            Self::Request { request } => request.method != Method::Get || request.body.is_some(),
            Self::Entries { work, .. } => work.changes_something(),
            Self::Published { .. }
            | Self::Users {}
            | Self::Now {}
            | Self::Site {}
            | Self::Random {}
            | Self::SignedWith { .. }
            // They hold to it too.
            | Self::Others { .. }
            | Self::Settings {}
            | Self::Pages { .. }
            | Self::Secret { .. }
            | Self::Signed { .. }
            | Self::Rows { .. }
            | Self::Count { .. }
            | Self::Groups { .. }
            | Self::Sum { .. } => false,
        }
    }

    /// Whether the site doesn't hear when the answer would be another one.
    const fn is_about_elsewhere(&self) -> bool {
        matches!(
            self,
            Self::Users {} | Self::Now {} | Self::Site {} | Self::Random {} | Self::Request { .. }
        )
    }
}

/// Answers one plugin during one call.
pub struct Answers {
    /// What an administrator has allowed it.
    pub granted: Arc<BTreeSet<Permission>>,
    pub manifest: Arc<Manifest>,
    /// What its tables are called, and how much they take.
    pub tables: Arc<Tables>,
    /// Who set the call off. Then both limits hold: what the plugin may do, and what this person may do.
    pub person: Option<Uuid>,
    /// Somebody who uses the plugin right now, and through what. Nobody when it was only something they did elsewhere, such
    /// as to publish a post.
    pub caller: Option<Caller>,
    /// It's only called to see whether it works. Then nothing goes out, and nothing is kept.
    pub is_a_try: bool,
    /// Somebody only looks at something, so this changes nothing.
    pub only_reads: bool,
    /// Anybody on the internet has set it off, and can make it fail.
    pub is_strangers: bool,
    /// A plugin that offers a hook has asked for it.
    pub is_asked_by_another: bool,
    /// Who waits for it.
    pub purpose: Purpose,
    /// How long it waited behind other calls and other plugins to get at the database.
    pub(super) held_up: std::sync::Mutex<Duration>,
    /// What the answer is made from.
    pub(super) sources: Sources,
    /// The same for the whole call.
    pub(super) kept: OnceCell<Kept>,
    pub(super) mail: Mutex<Option<Open>>,
}

impl std::fmt::Debug for Answers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Answers")
            .field("granted", &self.granted)
            .field("person", &self.person)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Site for Answers {
    async fn answer(&self, plugin: &str, question: Value) -> Result<Value, String> {
        let question: Question = serde_json::from_value(question)
            .map_err(|error| format!("the site doesn't know this question: {error}"))?;
        match self.reply(question).await {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(plugin, %error, "a question of a plugin couldn't be answered");
                Err("the site couldn't answer".to_owned())
            }
        }
    }

    fn counts(&self) -> bool {
        !self.is_strangers
    }

    fn has_held_up(&self) -> Duration {
        *self.held_up.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Answers {
    pub fn new(granted: Arc<BTreeSet<Permission>>, manifest: Arc<Manifest>, tables: Arc<Tables>) -> Self {
        Self {
            granted,
            manifest,
            tables,
            person: None,
            caller: None,
            is_a_try: false,
            only_reads: false,
            is_strangers: false,
            is_asked_by_another: false,
            purpose: Purpose::Saving,
            held_up: std::sync::Mutex::default(),
            sources: Sources::default(),
            kept: OnceCell::new(),
            mail: Mutex::new(None),
        }
    }

    /// What the owner has chosen.
    pub(super) async fn settings(&self) -> laravel::Result<&Kept> {
        self.sources.settings();
        let slug = &self.manifest.slug;
        self.kept.get_or_try_init(|| settings::read(slug)).await
    }

    pub(super) fn check(&self, permission: &Permission) -> Result<(), String> {
        if self.granted.contains(permission) {
            Ok(())
        } else {
            Err(format!("the plugin isn't allowed `{permission}`"))
        }
    }

    async fn reply(&self, question: Question) -> laravel::Result<Result<Value, String>> {
        if self.only_reads && question.changes_something() {
            return Ok(Err(
                "somebody only looks at this, so nothing can be changed or sent. Other servers can be asked with `get` and no body".to_owned()
            ));
        }
        if question.is_about_elsewhere() {
            self.sources.elsewhere();
        }
        match question {
            Question::Published {
                ty,
                language,
                limit,
                after,
            } => {
                if let Err(no) = self.check(&Permission::ReadPublished(ty.clone())) {
                    return Ok(Err(no));
                }
                let language = match language.map(|tag| tag.parse()).transpose() {
                    Ok(language) => language,
                    Err(_) => return Ok(Err("`language` isn't one".to_owned())),
                };
                self.sources.published();
                let limit = limit.unwrap_or(20).clamp(1, MOST);
                published(&ty, language, limit, after.as_deref()).await
            }
            Question::Entries { ty, work } => entries::answer(self, ty, work).await,
            Question::Users {} => {
                if let Err(no) = self.check(&Permission::ReadUsers) {
                    return Ok(Err(no));
                }
                if let Some(person) = self.person {
                    let person = people::find(person).await?;
                    if !person.is_some_and(|person| person.access.has(LIST_USERS)) {
                        return Ok(Err("the person who set this off may not see the users".to_owned()));
                    }
                }
                let users = people::list().await?.into_iter();
                let users: Vec<_> = users
                    .map(|user| json!({ "id": user.id, "name": user.name, "email": user.email, "role": user.role }))
                    .collect();
                Ok(Ok(json!({ "users": users })))
            }
            Question::Now {} => Ok(Ok(laravel::now().timestamp().as_millisecond().into())),
            Question::Settings {} => {
                let kept = self.settings().await?;
                let now = kept.now(&self.manifest);
                let secrets = self.manifest.settings.iter().filter(|setting| {
                    setting.is_secret() && setting.counts(&now) && kept.given(setting, &now) == Given::Yes
                });
                let secrets: Vec<_> = secrets.map(|setting| &setting.key).collect();
                Ok(Ok(json!({ "values": now, "secrets": secrets })))
            }
            Question::Pages { language } => {
                let now = self.settings().await?.now(&self.manifest);
                let pages = self
                    .manifest
                    .settings
                    .iter()
                    .filter(|one| one.kind == SettingKind::Page);
                let pages = pages.filter_map(|one| Some((one.key.as_str(), now.get(&one.key)?.parse().ok()?)));
                let pages: Vec<(&str, Id)> = pages.collect();
                let Ok(language) = language.parse() else {
                    return Ok(Err("`language` isn't one".to_owned()));
                };
                if pages.is_empty() {
                    return Ok(Ok(json!({})));
                }
                self.sources.published();
                let storage = LaravelStore::new();
                let host = laravel::resolve::<ServerHost>().await?;
                let Some(visitors) = Visitors::new(&storage, host.elements()).await? else {
                    return Ok(Ok(json!({})));
                };
                let groups = pages.iter().map(|(_, page)| *page).collect();
                let addresses = visitors.addresses_in(groups, &language).await?;
                let there = pages
                    .iter()
                    .filter_map(|(key, page)| Some(((*key).to_owned(), encoded(addresses.get(page)?).into())));
                Ok(Ok(Value::Object(there.collect())))
            }
            Question::Secret { key } => {
                if let Err(no) = self.check(&Permission::ReadSecret(key.clone())) {
                    return Ok(Err(no));
                }
                let secret = self.settings().await?.secret(&self.manifest, &key, None);
                Ok(secret.map(Value::from))
            }
            Question::Request { request } => network::request(self, request).await,
            Question::MailServer { step } => network::mail(self, step).await,
            Question::Email { letter } => letters::send(self, letter).await,
            Question::EmailToPerson { letter } => letters::send_to(self, letter).await,
            Question::Webhook { message } => webhooks::send(self, message).await,
            Question::Others { hook, about, only } => offers::ask(self, &hook, &about, only.as_deref()).await,
            Question::Tell { what, about } => offers::tell(self, &what, about).await,
            Question::Site {} => {
                let main = language::main(&LaravelStore::new()).await?;
                Ok(Ok(json!({
                    "name": site::title().await?, "language": main.as_str(),
                    "address": Address::current().map(|address| address.name().to_owned()),
                })))
            }
            Question::Random {} => {
                let mut bytes = [0; 32];
                SystemRandom.fill_bytes(&mut bytes)?;
                Ok(Ok(hex(&bytes).into()))
            }
            Question::SignedWith { key, text, signature } => {
                let secret = self.settings().await?.secret_that_checks(&self.manifest, &key);
                Ok(secret.map(|secret| is_signed_with(&secret, &text, &signature).into()))
            }
            Question::Signed {
                public_key,
                text,
                signature,
            } => Ok(Ok(is_signed(&public_key, &text, &signature).into())),
            Question::Rows { rows } => tables::rows(self, &rows).await,
            Question::Count { rows } => tables::count(self, &rows).await,
            Question::Sum { rows, column } => tables::sum(self, &rows, &column).await,
            Question::Groups { rows, groups } => tables::groups(self, &rows, &groups).await,
            Question::Change { changes } => tables::change(self, changes).await,
        }
    }
}

/// In the same time whatever is wrong with it.
fn is_signed_with(secret: &str, text: &str, signature: &str) -> bool {
    let byte = |at: usize| {
        signature
            .get(at..at + 2)
            .and_then(|two| u8::from_str_radix(two, 16).ok())
    };
    let bytes: Option<Vec<u8>> = (0..signature.len()).step_by(2).map(byte).collect();
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    bytes.is_some_and(|bytes| hmac::verify(&key, text.as_bytes(), &bytes).is_ok())
}

/// What can't be read was signed by nobody.
fn is_signed(public_key: &str, text: &str, signature: &str) -> bool {
    let (Ok(key), Ok(signature)) = (STANDARD.decode(public_key), STANDARD.decode(signature)) else {
        return false;
    };
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key)
        .verify(text.as_bytes(), &signature)
        .is_ok()
}

/// Everybody can read this, so it doesn't matter who asks.
async fn published(
    ty: &str,
    language: Option<LanguageTag>,
    limit: u32,
    after: Option<&str>,
) -> laravel::Result<Result<Value, String>> {
    let storage = LaravelStore::new();
    let host = laravel::resolve::<ServerHost>().await?;
    let Some(visitors) = Visitors::new(&storage, host.elements()).await? else {
        return Ok(Ok(json!({ "entries": [], "older": null })));
    };
    let language = language.unwrap_or_else(|| visitors.main().clone());
    let found = match visitors.newest_of(ty, &language, after, limit).await {
        Ok(found) => found,
        Err(Error::NotFound) => return Ok(Err("`after` isn't a place in the list".to_owned())),
        Err(error) => return Err(error.into()),
    };
    let entries: Vec<_> = found
        .posts
        .iter()
        .map(|shown| {
            json!({
                "id": shown.post.id.to_string(), "title": shown.post.title, "address": shown.address,
                "language": language.as_str(), "published_at": shown.post.published_at.map(Timestamp::unix_millis),
            })
        })
        .collect();
    Ok(Ok(json!({ "entries": entries, "older": found.older })))
}
