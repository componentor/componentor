//! What plugins can ask the site, and whether they may (record 0018, Decisions 19 and 20). The plugin's own code is never
//! trusted to check anything.

use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use componentor_core::access::roles::LIST_USERS;
use componentor_core::operations::Host as _;
use componentor_core::visitors::Visitors;
use componentor_core::{Error, LanguageTag, Timestamp};
use componentor_plugin_host::Site;
use componentor_plugin_package::{Manifest, Permission};
use componentor_plugin_sdk::emails::Letter;
use componentor_plugin_sdk::network::{Method, Request, Step};
use componentor_plugin_sdk::tables::{Changes, Rows};
use componentor_store_laravel::LaravelStore;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex, OnceCell};

use super::given::Sources;
use super::letters;
use super::network::{self, Open};
use super::settings::{self, Given, Kept};
use super::tables::{self, Tables};
use crate::api::ServerHost;
use crate::people;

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
    /// The names and addresses of the site's users.
    Users {},
    /// The time, in milliseconds since 1970.
    Now {},
    /// What the owner has chosen, and the names of the secrets that are there.
    Settings {},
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
    /// Several changes of its rows as one.
    Change {
        changes: Changes,
    },
}

impl Question {
    /// Each is named here, so that a new one can't be forgotten.
    fn changes_something(&self) -> bool {
        match self {
            Self::Change { .. } | Self::MailServer { .. } | Self::Email { .. } => true,
            // Another server can do anything with these. Only this one asks for something and no more.
            Self::Request { request } => request.method != Method::Get || request.body.is_some(),
            Self::Published { .. }
            | Self::Users {}
            | Self::Now {}
            | Self::Settings {}
            | Self::Secret { .. }
            | Self::Signed { .. }
            | Self::Rows { .. }
            | Self::Count { .. }
            | Self::Sum { .. } => false,
        }
    }

    /// Whether the site doesn't hear when the answer would be another one.
    const fn is_about_elsewhere(&self) -> bool {
        matches!(self, Self::Users {} | Self::Now {} | Self::Request { .. })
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
    /// It's only called to see whether it works. Then nothing goes out, and nothing is kept.
    pub is_a_try: bool,
    /// Somebody only looks at something, so this changes nothing.
    pub only_reads: bool,
    /// Anybody on the internet has set it off, and can make it fail.
    pub is_strangers: bool,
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
            is_a_try: false,
            only_reads: false,
            is_strangers: false,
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
            Question::Signed {
                public_key,
                text,
                signature,
            } => Ok(Ok(is_signed(&public_key, &text, &signature).into())),
            Question::Rows { rows } => tables::rows(self, &rows).await,
            Question::Count { rows } => tables::count(self, &rows).await,
            Question::Sum { rows, column } => tables::sum(self, &rows, &column).await,
            Question::Change { changes } => tables::change(self, changes).await,
        }
    }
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
