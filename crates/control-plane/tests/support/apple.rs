//! The app with Apple turned on, and what Apple tells it by itself.

use laravel::Application;
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::MakesHttpRequests as _;
use serde_json::{Value, json};

use super::mailbox::{Mailbox, configure};
use super::providers::Someone;
use super::stand_in::{SETTINGS, apple_keys};

pub const NOTICES: &str = "/auth/apple/notices";

/// With a mailbox too.
pub fn create() -> Application {
    app::testing::prepare(configure(&Mailbox::default()))
        .with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "mailbox")
        .with_envs(apple_keys::settings())
        .create()
}

/// An honest notice about someone, which happened just now.
pub fn notice(what: &str, id: &str, someone: Someone) -> Value {
    let now = laravel::now().timestamp().as_second();
    json!({
        "iss": "https://appleid.apple.com",
        "aud": apple_keys::CLIENT_ID,
        "iat": now,
        "jti": id,
        "events": { "type": what, "sub": someone.id.to_string(), "event_time": now },
    })
}

/// Post it as Apple does, signed with its key, and see what the app answers.
pub async fn tell(app: &Application, claims: &Value) -> u16 {
    tell_signed(app, &apple_keys::signed("RS256", claims)).await
}

pub async fn tell_signed(app: &Application, payload: &str) -> u16 {
    let answer = app.post(NOTICES).json(json!({ "payload": payload })).await;
    answer.assert_header_missing("set-cookie").status().as_u16()
}

/// The login of someone at Apple.
pub async fn login_id(someone: Someone) -> Option<Uuid> {
    db::table("identities")
        .filter(col("provider").eq("apple") & col("provider_user_id").eq(someone.id.to_string()))
        .value("id")
        .await
        .unwrap()
}
