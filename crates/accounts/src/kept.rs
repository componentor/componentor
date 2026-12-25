//! What the session remembers while someone sets up a second step. The browser never sees it: the session's
//! content is in the database, encrypted.

use std::time::Duration;

use laravel::session::Session;
use serde::{Deserialize, Serialize};

use crate::second_step;
use crate::session::now;

/// How long someone may take for something that began in this browser.
pub const IN_TIME: Duration = Duration::from_mins(10);

const NEW_APP: &str = "account.new_app";
const NEW_CODES: &str = "account.new_codes";

/// The secret for an authenticator app that is being set up. It becomes theirs only when it's sure that
/// the app has it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewApp {
    pub secret: String,
    /// The half-minute of the first code, once that was right.
    pub proved: Option<i64>,
    started_at: i64,
}

impl NewApp {
    /// The one that is being set up, or a new one.
    pub fn current(session: &Session) -> Self {
        Self::waiting(session).unwrap_or_else(|| {
            let app = Self {
                secret: second_step::new_secret(),
                proved: None,
                started_at: now().as_second(),
            };
            session.put(NEW_APP, &app);
            app
        })
    }

    #[must_use]
    pub fn waiting(session: &Session) -> Option<Self> {
        session.get(NEW_APP).filter(|app: &Self| in_time(app.started_at))
    }

    pub fn proved(self, session: &Session, half_minute: i64) {
        let proved = Some(half_minute);
        session.put(NEW_APP, Self { proved, ..self });
    }

    pub fn forget(session: &Session) {
        session.forget(NEW_APP);
    }
}

/// Recovery codes that someone sees, but hasn't saved yet. They don't work before that.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCodes {
    pub codes: Vec<String>,
    started_at: i64,
}

impl NewCodes {
    pub fn current(session: &Session) -> Self {
        Self::waiting(session).unwrap_or_else(|| {
            let codes = Self {
                codes: second_step::new_codes(),
                started_at: now().as_second(),
            };
            session.put(NEW_CODES, &codes);
            codes
        })
    }

    #[must_use]
    pub fn waiting(session: &Session) -> Option<Self> {
        session.get(NEW_CODES).filter(|codes: &Self| in_time(codes.started_at))
    }

    pub fn forget(session: &Session) {
        session.forget(NEW_CODES);
    }
}

/// Whether it began less than [`IN_TIME`] ago.
pub fn in_time(since: i64) -> bool {
    let age = now().as_second() - since;
    u64::try_from(age).is_ok_and(|age| age < IN_TIME.as_secs())
}
