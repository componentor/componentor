//! Plugins that change something on its way to a visitor. Whatever they do, the visitor gets the page (Decision 8).

use std::sync::Arc;
use std::time::Duration;

use componentor_core::page::{Elements, FromPlugins, Wanted};
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Hook;
use laravel::http::Request;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;

use crate::http::handlers::visitors::Asks;
use crate::plugins::given::{self, Opened};
use crate::plugins::set::Set;

/// After this, no more plugins are asked for the same page.
const PATIENCE: Duration = Duration::from_secs(3);

/// The filters for one page.
#[derive(Debug)]
pub struct Filters {
    set: Arc<Set>,
    until: Instant,
}

impl Filters {
    #[must_use]
    pub fn of(request: &Request) -> Self {
        Self {
            set: crate::plugins::of(request),
            until: Instant::now() + PATIENCE,
        }
    }

    pub(crate) async fn here() -> laravel::Result<Self> {
        Ok(Self {
            set: crate::plugins::here().await?,
            until: Instant::now() + PATIENCE,
        })
    }

    /// What elements get, and whether another visitor can get something else.
    pub(crate) async fn given(
        &self,
        wanted: Vec<Wanted>,
        elements: &Elements,
        language: &str,
        asks: Asks<'_>,
    ) -> laravel::Result<(FromPlugins, bool)> {
        let got = given::give(Opened {
            set: &self.set,
            elements,
            wanted,
            language,
            asks,
        });
        let got = got.await?;
        Ok((got.given, got.is_for_one))
    }

    /// Whether there is anybody to ask. What they get isn't made otherwise.
    #[must_use]
    pub fn has(&self, hook: Hook) -> bool {
        !self.set.at(hook).is_empty()
    }

    /// Let each plugin at `hook` change all of these. `put` makes the next one of what a plugin got and what it answered,
    /// or says what is wrong with that.
    pub async fn pass<One, Answer>(
        &self,
        hook: Hook,
        mut all: Vec<One>,
        put: impl Fn(&One, Answer) -> Result<One, String> + Sync,
    ) -> Vec<One>
    where
        One: Serialize + Send + Sync,
        Answer: DeserializeOwned,
    {
        if all.is_empty() {
            return all;
        }
        for handler in self.set.at(hook) {
            let slug = &handler.plugin.entry.slug;
            if Instant::now() >= self.until {
                tracing::warn!(plugin = slug, hook = hook.name(), "there was no time left for a filter");
                break;
            }
            let Ok(input) = serde_json::to_value(&all) else { break };
            let read = |answer| {
                let answers: Vec<Answer> = serde_json::from_value(answer).map_err(|error| error.to_string())?;
                if answers.len() != all.len() {
                    return Err(format!("it got {}, and answered with {}", all.len(), answers.len()));
                }
                all.iter().zip(answers).map(|(one, answer)| put(one, answer)).collect()
            };
            // Everybody gets this page, so it doesn't matter who asks for it.
            let plugin = &handler.plugin;
            match plugin
                .call_and_read(None, Purpose::Visitor, &handler.function, &input, read)
                .await
            {
                Ok(changed) => all = changed,
                // Those are said where they happen, and not for each visitor.
                Err(Failed::Paused(_) | Failed::CannotStart(_)) => {}
                Err(why) => tracing::warn!(plugin = slug, hook = hook.name(), %why, "a filter failed"),
            }
        }
        all
    }
}
