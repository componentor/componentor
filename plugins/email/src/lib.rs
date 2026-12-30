//! The email plugin (record 0001, Decision 85, and record 0007).
//!
//! It sends one email through the supplier that is chosen in its settings, and gives the same answers whoever that
//! is. Waiting, trying again and keeping what is unsent belong to whoever uses it.
//!
//! A site runs it in the plugin sandbox, where the site makes the connections and keeps the keys: the crate in `sandbox/`
//! is the plugin itself, and has this one in it. Our own server has it built in. There it gets only what it would get in the
//! sandbox: its own settings, and connections to the chosen supplier. It doesn't use Laravel, so it has no way to anything
//! else.

mod message;
mod mime;
mod network;
mod report;
mod settings;
mod supplier;
pub mod suppliers;
mod words;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::SystemTime;

pub use self::message::{Address, Checked, Field, Message};
#[cfg(all(feature = "testing", not(target_family = "wasm")))]
pub use self::network::StandIn;
pub use self::network::{Connection, Host, Method, Network, NetworkError, Request, Response};
pub use self::report::{Call, Failure, ReportError, Why};
pub use self::settings::{Kind, Secret, Setting, Settings, SettingsError, Wrong};
pub use self::supplier::{Abilities, Context, Later, Outcome, Problem, Reason, Supplier};
pub use self::words::Words;

/// What the app that uses the plugin tells it about where it runs.
#[derive(Debug, Clone, Default)]
pub struct Surroundings {
    /// Someone develops on this computer. Only then may the log hold whole emails, and SMTP go without TLS to this
    /// computer.
    pub development: bool,
    /// Where the connections go instead.
    #[cfg(all(feature = "testing", not(target_family = "wasm")))]
    pub stand_in: Option<StandIn>,
}

/// The time. In the sandbox there is no clock, and the site says it.
pub(crate) fn now() -> SystemTime {
    #[cfg(not(target_family = "wasm"))]
    let now = SystemTime::now();
    #[cfg(target_family = "wasm")]
    let now = {
        let since = componentor_plugin_sdk::now().ok().and_then(|now| now.try_into().ok());
        SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(since.unwrap_or_default())
    };
    now
}

/// The suppliers to choose from.
#[derive(Clone)]
pub struct Suppliers(Vec<Arc<dyn Supplier>>);

impl Suppliers {
    /// Those that come with the plugin.
    #[must_use]
    pub fn ours() -> Self {
        Self(suppliers::ours())
    }

    /// Add one from another package. It replaces one with the same slug.
    #[must_use]
    pub fn with(mut self, supplier: impl Supplier) -> Self {
        self.0.retain(|other| other.slug() != supplier.slug());
        self.0.push(Arc::new(supplier));
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn Supplier> {
        self.0.iter().map(AsRef::as_ref)
    }
}

impl std::fmt::Debug for Suppliers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter().map(Supplier::slug)).finish()
    }
}

/// The chosen supplier, ready to send.
pub struct Sender {
    supplier: Arc<dyn Supplier>,
    settings: Settings,
    network: Network,
    development: bool,
}

impl Sender {
    /// Choose a supplier by its slug, with the values of its settings.
    ///
    /// # Errors
    ///
    /// Fails when there is no such supplier, or a setting is missing or wrong. The error never has the value in it.
    pub fn open(
        suppliers: &Suppliers,
        chosen: &str,
        values: &BTreeMap<String, String>,
        surroundings: Surroundings,
    ) -> Result<Self, SettingsError> {
        let supplier = suppliers
            .0
            .iter()
            .find(|supplier| supplier.slug() == chosen)
            .ok_or_else(|| SettingsError::new("supplier", Wrong::Unknown))?;
        let settings = Settings::check(supplier.settings(), values)?;
        supplier.check(&settings, surroundings.development)?;
        let hosts = supplier.hosts(&settings);
        #[cfg(all(feature = "testing", not(target_family = "wasm")))]
        let network = Network::new(hosts, surroundings.stand_in);
        #[cfg(any(not(feature = "testing"), target_family = "wasm"))]
        let network = Network::new(hosts);
        Ok(Self {
            supplier: Arc::clone(supplier),
            settings,
            network: network.map_err(|_| SettingsError::new("supplier", Wrong::NoCertificates))?,
            development: surroundings.development,
        })
    }

    /// What the chosen supplier can do.
    #[must_use]
    pub fn abilities(&self) -> Abilities {
        self.supplier.abilities(&self.settings)
    }

    /// Send one email to one person.
    pub async fn send(&self, message: &Message) -> Outcome {
        match message.check() {
            Ok(message) => self.supplier.send(&self.context(), &message).await,
            Err(field) => Outcome::Refused {
                reason: Problem::Message(field).into(),
            },
        }
    }

    /// Read a call in which the supplier says which emails weren't delivered. Nothing in it is believed unless the
    /// supplier has signed it. The same failure can come more than once, so remember each
    /// [`event_id`](Failure::event_id) for at least [`Failure::KEPT`].
    ///
    /// # Errors
    ///
    /// Fails when the call isn't from the supplier, is too old, or can't be read, and when the supplier has no such
    /// calls.
    pub fn read_report(&self, call: &Call<'_>, now: SystemTime) -> Result<Vec<Failure>, ReportError> {
        self.supplier.read_report(&self.settings, call, now)
    }

    /// Remove an address from the supplier's own lists, such as the one of addresses that can't be reached.
    ///
    /// # Errors
    ///
    /// Fails when it must be tried again later.
    pub async fn forget(&self, address: &str) -> Result<(), Later> {
        let address = message::normal(address).ok_or(Later::from(Problem::Message(Field::To)))?;
        self.supplier.forget(&self.context(), &address).await
    }

    fn context(&self) -> Context<'_> {
        Context {
            settings: &self.settings,
            network: &self.network,
            development: self.development,
        }
    }
}

impl std::fmt::Debug for Sender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sender")
            .field("supplier", &self.supplier.slug())
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}
