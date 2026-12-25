//! Only writes to the log. It delivers nothing.

use async_trait::async_trait;

use crate::{Abilities, Checked, Context, Host, Outcome, Setting, Settings, Supplier};

#[derive(Debug, Clone, Copy)]
pub struct Log;

#[async_trait]
impl Supplier for Log {
    fn slug(&self) -> &'static str {
        "log"
    }

    fn name(&self) -> &'static str {
        "Only the log"
    }

    fn settings(&self) -> &'static [Setting] {
        &[]
    }

    fn hosts(&self, _: &Settings) -> Vec<Host> {
        Vec::new()
    }

    fn abilities(&self, _: &Settings) -> Abilities {
        Abilities {
            delivers: false,
            reports_failures: false,
            forgets: false,
            skips_repeats: false,
        }
    }

    async fn send(&self, context: &Context<'_>, message: &Checked) -> Outcome {
        if context.development {
            tracing::info!(
                id = message.id,
                from = message.from.email,
                to = message.to.email,
                subject = message.subject,
                text = message.text,
                html = message.html,
                "an email would be sent",
            );
        } else {
            // Who gets what is nobody's business who reads a log.
            tracing::info!(
                id = message.id,
                "an email would be sent, but only the log is chosen as supplier"
            );
        }
        Outcome::Accepted { id: None }
    }
}
