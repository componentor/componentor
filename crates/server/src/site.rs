//! What a site knows about itself, kept in its options.

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_core::access::AI_MAY_PUBLISH;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::Standing;
use componentor_core::ports::Storage;
use componentor_core::{Actor, Error, Kind, Query, Record, Result, Scalar};
use componentor_store_laravel::LaravelStore;
use laravel::db;
use serde_json::Value;

use crate::changes::{self, Changes, id, retry};

/// The option that holds the site's title.
const TITLE: &str = "site_title";

/// The site's title. Empty before it's set up.
pub async fn title() -> Result<String> {
    let option = find(&LaravelStore::new(), TITLE).await?;
    Ok(match option.as_ref().and_then(|option| option.get("value")) {
        Some(Scalar::Json(Value::String(title))) => title.clone(),
        _ => String::new(),
    })
}

pub async fn set_title(storage: &LaravelStore, changes: &mut Changes, title: &str) -> Result<()> {
    set(storage, changes, TITLE, Value::String(title.to_owned())).await
}

/// Whether AI tools may publish at all. Each connection needs the permission too.
pub async fn ai_may_publish() -> Result<bool> {
    let option = find(&LaravelStore::new(), AI_MAY_PUBLISH).await?;
    Ok(option.is_some_and(|option| option.get("value") == Some(&Scalar::Json(Value::Bool(true)))))
}

/// Let AI tools publish, or stop them all at once. Fails with [`Error::NotAllowed`] for someone who may not
/// change the site's settings.
pub async fn let_ai_publish(by: By, yes: bool) -> laravel::Result<()> {
    retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            let storage = LaravelStore::new();
            let access = Standing::of(&storage, id(by.person)).await?;
            if !access.has(MANAGE_OPTIONS) {
                return Err(Error::NotAllowed("this takes the right to change the site's settings".into()).into());
            }
            let mut changes = changes::by(Actor::user(access.user()))?;
            set(&storage, &mut changes, AI_MAY_PUBLISH, Value::Bool(yes)).await?;
            storage.apply(&changes.build()).await?;
            let action = if yes {
                Action::AiPublishingOn
            } else {
                Action::AiPublishingOff
            };
            audit::record(by, action, None, None).await
        })
        .await
    })
    .await
}

async fn set(storage: &LaravelStore, changes: &mut Changes, name: &str, value: Value) -> Result<()> {
    let value = Scalar::Json(value);
    if let Some(before) = find(storage, name).await? {
        changes.update(&before, before.clone().with("value", value))?;
    } else {
        changes.insert(
            Record::new(Kind::Option, changes.new_id()?)
                .with("name", Scalar::Text(name.into()))
                .with("value", value)
                .with("autoload", Scalar::Bool(true))
                .with("secret", Scalar::Bool(false))
                .with("source", Scalar::Text("core".into())),
        )?;
    }
    Ok(())
}

async fn find(storage: &LaravelStore, name: &str) -> Result<Option<Record>> {
    let query = Query::new(Kind::Option).column_eq("name", Scalar::Text(name.to_owned()));
    Ok(storage.query(&query.limit(1)).await?.records.pop())
}
