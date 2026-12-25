//! A supplier of email that keeps what it's given, and answers as a test wants. Nothing leaves this program.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use app::emails;
use app::sign_in::Providers;
use async_trait::async_trait;
use componentor_email::{
    Abilities, Call, Checked, Context, Failure, Host, Later, Outcome, Problem, ReportError, Setting, Settings,
    Supplier, Suppliers, Why,
};
use laravel::foundation::ApplicationBuilder;
use serde::{Deserialize, Serialize};

use super::stand_in::SETTINGS;

#[derive(Debug, Clone)]
pub struct Mail {
    pub id: String,
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
}

#[derive(Default)]
struct Inside {
    mails: Vec<Mail>,
    answers: VecDeque<Outcome>,
    /// What it answers when `answers` is empty. Accepted if this is.
    always: Option<Outcome>,
    forgotten: Vec<String>,
    tries: usize,
}

#[derive(Clone, Default)]
pub struct Mailbox(Arc<Mutex<Inside>>);

/// What a call to us says, in this supplier's own form.
#[derive(Serialize, Deserialize)]
pub struct News {
    pub event: String,
    pub id: String,
    pub address: String,
    pub why: String,
}

pub const SIGNATURE: (&str, &str) = ("x-signed-by", "mailbox");

pub fn try_again(after: Option<Duration>) -> Outcome {
    Outcome::TryAgain {
        after,
        maybe_sent: false,
        reason: Problem::Busy.into(),
    }
}

impl Mailbox {
    /// The one that the running app sends to.
    pub async fn here() -> Self {
        (*laravel::resolve::<Self>().await.unwrap()).clone()
    }

    /// Send what is due, and take what came.
    pub async fn open(&self) -> Vec<Mail> {
        emails::send_due().await.unwrap();
        self.take()
    }

    pub fn take(&self) -> Vec<Mail> {
        let mut mails = std::mem::take(&mut self.0.lock().unwrap().mails);
        mails.sort_by(|one, two| (&one.to, &one.subject).cmp(&(&two.to, &two.subject)));
        mails
    }

    /// Answer this to the next one.
    pub fn answer(&self, outcome: Outcome) {
        self.0.lock().unwrap().answers.push_back(outcome);
    }

    pub fn always(&self, outcome: Option<Outcome>) {
        self.0.lock().unwrap().always = outcome;
    }

    pub fn forgotten(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().forgotten)
    }

    /// How often it was asked to send.
    pub fn tries(&self) -> usize {
        std::mem::take(&mut self.0.lock().unwrap().tries)
    }
}

#[async_trait]
impl Supplier for Mailbox {
    fn slug(&self) -> &'static str {
        "mailbox"
    }

    fn name(&self) -> &'static str {
        "Mailbox"
    }

    fn settings(&self) -> &'static [Setting] {
        &[]
    }

    fn hosts(&self, _: &Settings) -> Vec<Host> {
        Vec::new()
    }

    fn abilities(&self, _: &Settings) -> Abilities {
        Abilities {
            delivers: true,
            reports_failures: true,
            forgets: true,
            skips_repeats: false,
        }
    }

    async fn send(&self, _: &Context<'_>, message: &Checked) -> Outcome {
        // Others get a chance to do something while it's on its way.
        tokio::task::yield_now().await;
        let mut inside = self.0.lock().unwrap();
        inside.tries += 1;
        let accepted = Outcome::Accepted { id: None };
        let outcome = inside.answers.pop_front().or(inside.always.clone()).unwrap_or(accepted);
        if matches!(outcome, Outcome::Accepted { .. }) {
            assert_eq!(message.from.email, "account@componentor.com");
            assert_eq!(message.reply_to.as_ref().unwrap().email, "post@siglar.no");
            inside.mails.push(Mail {
                id: message.id.clone(),
                to: message.to.email.clone(),
                subject: message.subject.clone(),
                text: message.text.clone(),
                html: message.html.clone().unwrap(),
            });
        }
        outcome
    }

    fn read_report(&self, _: &Settings, call: &Call<'_>, now: SystemTime) -> Result<Vec<Failure>, ReportError> {
        if call.header(SIGNATURE.0) != Some(SIGNATURE.1) {
            return Err(ReportError::NotSigned);
        }
        let news: Vec<News> = serde_json::from_slice(call.body).map_err(|_| ReportError::NotUnderstood)?;
        let failure = |news: News| Failure {
            event_id: news.event,
            message_id: Some(news.id),
            address: news.address,
            why: match news.why.as_str() {
                "address" => Why::Address,
                "complaint" => Why::Complaint,
                "blocked" => Why::Blocked,
                _ => Why::NotSent,
            },
            at: now.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs(),
        };
        Ok(news.into_iter().map(failure).collect())
    }

    async fn forget(&self, _: &Context<'_>, address: &str) -> Result<(), Later> {
        self.0.lock().unwrap().forgotten.push(address.to_owned());
        Ok(())
    }
}

/// The app with a mailbox. Add what makes it one for tests.
pub fn configure(mailbox: &Mailbox) -> ApplicationBuilder {
    let suppliers = Suppliers::ours().with(mailbox.clone());
    let mailbox = mailbox.clone();
    app::configure_with(Providers::configured, suppliers)
        .with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "mailbox")
        .with_services(move |app| {
            app.instance(mailbox.clone());
        })
}

pub fn create() -> laravel::Application {
    let app = app::testing::prepare(configure(&Mailbox::default()));
    app.with_envs(SETTINGS).with_env("EMAIL_SUPPLIER", "mailbox").create()
}
