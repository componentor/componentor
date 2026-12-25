//! People who are staff, and what they do.

use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::{MakesConsoleRequests, TestResponse};
use laravel::{Application, now};

use super::authenticator::Device;
use super::providers::{Browser, Someone};

pub const CY: Someone = Someone {
    id: 3,
    name: "Cy",
    email: "cy@example.com",
    verified: true,
};
pub const DI: Someone = Someone {
    id: 4,
    name: "Di",
    email: "di@example.com",
    verified: true,
};

/// What someone sees who is blocked for [`REASON`].
pub const REASON: &str = "You sent false messages in our name.";

pub async fn id_of(email: &str) -> Uuid {
    let id = db::table("people").filter(col("email").eq(email)).value("id").await;
    id.unwrap().expect("the person exists")
}

/// As if this person had got their first passkey a month ago.
pub async fn protected_long_ago(person: Uuid) {
    let then = now().timestamp() - std::time::Duration::from_hours(30 * 24);
    let them = db::table("people").filter(col("id").eq(person));
    them.update(values! { protected_since: then }).await.unwrap();
}

/// Someone with a passkey, who is staff but isn't signed in.
pub async fn appoint(app: &Application, someone: Someone) -> Device {
    let mut browser = Browser::new(app);
    browser.ip = [10, 9, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    let mut device = app.scope(async || Device::new()).await;
    browser.add_passkey(&mut device, "Key").await;
    let person = app.scope(async || id_of(someone.email).await).await;
    app.scope(async || protected_long_ago(person).await).await;
    app.command(&format!("staff:add {person} --by Test"))
        .await
        .assert_successful();
    device
}

/// [`appoint`], signed in with the passkey just now.
pub async fn staff(app: &Application, someone: Someone) -> Browser<'_> {
    let device = appoint(app, someone).await;
    let mut browser = Browser::new(app);
    browser.ip = [10, 9, 1, u8::try_from(someone.id).unwrap()].into();
    browser
        .use_passkey(&device, "sign-in")
        .await
        .assert_redirect_to("/account");
    browser
}

impl Browser<'_> {
    pub async fn block(&mut self, person: Uuid) -> TestResponse {
        self.post(&format!("/staff/people/{person}/block"), &[("reason", REASON)])
            .await
    }

    pub async fn lift(&mut self, block: Uuid) -> TestResponse {
        self.post(
            &format!("/staff/blocks/{block}/lift"),
            &[("reason", "It was a mistake.")],
        )
        .await
    }

    pub async fn keep_blocked(&mut self, block: Uuid) -> TestResponse {
        self.post(
            &format!("/staff/blocks/{block}/keep"),
            &[("reason", "We looked again.")],
        )
        .await
    }

    pub async fn appeal(&mut self, text: &str) -> TestResponse {
        self.post("/account/blocked/appeal", &[("text", text)]).await
    }
}
