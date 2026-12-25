//! The supplier that the settings name, ready to send.
//!
//! - `EMAIL_SUPPLIER` is its name in the email plugin: `sendgrid`, `smtp` or `log`. Empty means that nothing is sent.
//! - `EMAIL_` and the name of a setting is that setting, such as `EMAIL_KEY`. The plugin's README lists them.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use componentor_email::{Abilities, Sender, SettingsError, Suppliers, Surroundings};
use laravel::config::app::Environment;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::time::Timestamp;

use crate::session::now;
use crate::sign_in::Providers;

/// What the environment says. Without `Debug`, because it has keys in it.
struct Settings {
    supplier: String,
    values: BTreeMap<String, String>,
}

/// Opens the supplier when the app starts. A setting that is missing or wrong stops the app.
#[derive(Debug)]
pub struct EmailProvider {
    pub suppliers: Suppliers,
    /// Without a way to sign in there are no accounts to write to, and no supplier is opened.
    pub sign_in: fn(&Config) -> Providers,
}

impl ServiceProvider for EmailProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let read = |name: &str| env.get::<String>(&format!("EMAIL_{}", name.to_uppercase()));
        let supplier = read("supplier").unwrap_or_default().trim().to_owned();
        let chosen = self.suppliers.iter().find(|one| one.slug() == supplier);
        let values = chosen
            .map_or(&[][..], componentor_email::Supplier::settings)
            .iter()
            .filter_map(|setting| Some((setting.key.to_owned(), read(setting.key)?)))
            .collect();
        config.set(Settings { supplier, values });
    }

    fn register(&self, app: &mut Registrar) {
        let opened = if (self.sign_in)(app.config()).is_empty() {
            Ok(None)
        } else {
            open(app.config(), &self.suppliers)
        };
        app.instance(Office {
            sender: opened,
            state: Mutex::default(),
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        match &app.resolve::<Office>().await?.sender {
            Ok(_) => Ok(()),
            // It never has the value in it.
            Err(error) => Err(std::io::Error::other(format!("the settings for email are wrong: {error}")).into()),
        }
    }
}

fn open(config: &Config, suppliers: &Suppliers) -> Result<Option<Sender>, SettingsError> {
    let settings = config.section::<Settings>();
    if settings.supplier.is_empty() {
        return Ok(None);
    }
    #[allow(clippy::needless_update, reason = "the plugin's own tests give it one more field")]
    let surroundings = Surroundings {
        development: matches!(config.app.env, Environment::Local),
        ..Surroundings::default()
    };
    Sender::open(suppliers, &settings.supplier, &settings.values, surroundings).map(Some)
}

/// Whether the settings name a supplier that tells us about emails that weren't delivered.
#[must_use]
pub(crate) fn hears_back(config: &Config, suppliers: &Suppliers) -> bool {
    matches!(open(config, suppliers), Ok(Some(sender)) if sender.abilities().reports_failures)
}

/// Where this copy of the app sends from.
#[derive(Debug)]
pub struct Office {
    sender: Result<Option<Sender>, SettingsError>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The supplier asked for a pause until then.
    rests_until: Option<Timestamp>,
    is_sending: bool,
    /// More came while it was sending.
    more: bool,
}

impl Office {
    pub(super) async fn get() -> laravel::Result<laravel::container::Inject<Self>> {
        laravel::resolve::<Self>().await
    }

    pub(super) async fn is_open() -> laravel::Result<bool> {
        Ok(Self::get().await?.sender().is_some())
    }

    pub(super) fn sender(&self) -> Option<&Sender> {
        self.sender.as_ref().ok()?.as_ref()
    }

    pub(super) fn abilities(&self) -> Option<Abilities> {
        self.sender().map(Sender::abilities)
    }

    fn state<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn rest_until(&self, until: Timestamp) {
        self.state(|state| state.rests_until = state.rests_until.max(Some(until)));
    }

    pub(super) fn is_resting(&self) -> bool {
        self.state(|state| state.rests_until.is_some_and(|until| now() < until))
    }

    /// Take the turn to send. If this copy is at it already, that one looks once more before it stops.
    pub(super) fn begin(&self) -> Option<Turn<'_>> {
        let begins = self.state(|state| {
            state.more = state.is_sending;
            !std::mem::replace(&mut state.is_sending, true)
        });
        begins.then_some(Turn(self))
    }
}

/// Only one task of this copy sends at a time. Other copies can send at the same moment.
pub(super) struct Turn<'a>(&'a Office);

impl Turn<'_> {
    /// Whether more came while it was sending.
    pub(super) fn has_more(&self) -> bool {
        self.0.state(|state| std::mem::take(&mut state.more))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.state(|state| state.is_sending = false);
    }
}
