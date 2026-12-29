//! Disconnecting Apple and deleting an account that has it: Apple is told, if people go there once more (record 0003,
//! Decision 40).

use crate::support::apple::{create, login_id};
use crate::support::authenticator::Device;
use crate::support::mailbox::Mailbox;
use crate::support::providers::{ANN, BO, Browser, Someone, apple_exchange, honest, revoked};
use laravel::db::{self, col};
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const SECURITY: &str = "/account/security";
const DELETE: &str = "/account/delete";

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// Ann has Google and Apple, both for a month, and has just signed in.
async fn ann(app: &Application) -> Browser<'_> {
    app.freeze_second();
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    ann.connect("apple", ANN).await.assert_redirect_to(SECURITY);
    app.travel(30.days());
    ann.sign_in("google", ANN).await;
    ann
}

async fn page_about_it() -> String {
    format!("/account/logins/{}/disconnect", login_id(ANN).await.unwrap())
}

#[laravel::test(app = create)]
async fn whoever_goes_to_apple_once_more_takes_the_permission_back(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    let mut elsewhere = Browser::new(&app);
    elsewhere.sign_in("apple", ANN).await;
    let id = login_id(ANN).await.unwrap().to_string();

    // The button on the page of the logins leads to the question.
    let about = page_about_it().await;
    ann.post(&format!("/account/logins/{id}/remove"), &[])
        .await
        .assert_redirect_to(&about);
    let page = ann.get(&about).await;
    assert_says(&page, "Continue with Apple");
    assert_says(&page, "Disconnect it only here");
    assert!(login_id(ANN).await.is_some());

    let trip = ann.leave_for("apple", &[("for", "disconnect"), ("login", &id)]).await;
    ann.arrive("apple", &trip.answer(ANN))
        .await
        .assert_redirect_to(SECURITY);
    let page = ann.get(SECURITY).await;
    assert_says(&page, "Apple is disconnected.");
    assert_says(&page, "Apple no longer shares anything with us.");
    assert_eq!(revoked(&http), ["the refresh token of 1"]);
    assert_eq!((login_id(ANN).await, elsewhere.who().await), (None, None));
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
}

#[laravel::test(app = create)]
async fn whoever_cant_go_there_leaves_just_the_same(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    let id = login_id(ANN).await.unwrap();
    ann.post(&format!("/account/logins/{id}/remove"), &[("only_here", "true")])
        .await
        .assert_redirect_to(SECURITY);
    let page = ann.get(SECURITY).await;
    assert_says(
        &page,
        "Apple still lists Componentor among the apps that you use it for.",
    );
    assert_says(&page, "href=\"https://account.apple.com\"");
    assert_eq!((login_id(ANN).await, revoked(&http).len()), (None, 0));
}

#[laravel::test(app = create)]
async fn apple_can_say_no_and_the_login_is_still_gone(app: Application) {
    let mut ann = {
        let _http = honest();
        ann(&app).await
    };
    let id = login_id(ANN).await.unwrap().to_string();
    let http = client::fake()
        .with("https://appleid.apple.com/auth/revoke", client::response().status(503))
        .with("https://appleid.apple.com/auth/token", apple_exchange)
        .prevent_stray_requests();
    let trip = ann.leave_for("apple", &[("for", "disconnect"), ("login", &id)]).await;
    ann.arrive("apple", &trip.answer(ANN)).await;
    let page = ann.get(SECURITY).await;
    assert_says(&page, "Apple is disconnected.");
    assert_says(&page, "Remove it at Apple");
    assert_eq!((login_id(ANN).await, revoked(&http).len()), (None, 1));
}

/// Neither the login of somebody else, nor another login at Apple than the one they asked for.
#[laravel::test(app = create)]
async fn only_that_very_login_is_disconnected(app: Application) {
    let http = honest();
    let second = Someone { id: 11, ..ANN };
    let mut ann = ann(&app).await;
    ann.connect("apple", second).await.assert_redirect_to(SECURITY);
    let mut bo = Browser::new(&app);
    bo.sign_up("apple", BO).await;
    let (hers, other, bos) = (login_id(ANN).await, login_id(second).await, login_id(BO).await);

    for (id, comes_back_as) in [(hers, second), (hers, BO), (bos, ANN), (bos, BO), (None, ANN)] {
        let id = id.map(|id| id.to_string());
        let mut form = vec![("for", "disconnect")];
        form.extend(id.as_deref().map(|id| ("login", id)));
        let trip = ann.leave_for("apple", &form).await;
        ann.arrive("apple", &trip.answer(comes_back_as)).await;
    }
    assert_eq!(
        (login_id(ANN).await, login_id(second).await, login_id(BO).await),
        (hers, other, bos)
    );
    assert!(revoked(&http).is_empty());
    // Another person's isn't shown either.
    let path = format!("/account/logins/{}/disconnect", bos.unwrap());
    ann.get(&path).await.assert_redirect_to(SECURITY);
    ann.get("/account/logins/nonsense/disconnect").await.assert_status(404);
}

#[laravel::test(app = create)]
async fn it_needs_a_fresh_check_at_both_ends(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    let id = login_id(ANN).await.unwrap().to_string();
    let forms = [
        vec![("for", "disconnect"), ("login", &*id)],
        vec![("for", "delete")],
        vec![("for", "delete-at-once")],
    ];
    // It ends while they're away.
    for form in &forms {
        ann.sign_in("google", ANN).await;
        app.travel((9 * 60).seconds());
        let trip = ann.leave_for("apple", form).await;
        app.travel(2.minutes());
        let answer = ann.arrive("apple", &trip.answer(ANN)).await;
        let to = answer.header("location").unwrap();
        assert!(to.starts_with("/account/confirm?next="), "{to}");
    }
    // It was over before they left.
    for form in &forms {
        let answer = ann.post("/auth/apple", form).await;
        let to = answer.header("location").unwrap();
        assert!(to.starts_with("/account/confirm?next="), "{to}");
    }
    let mut stranger = Browser::new(&app);
    for form in &forms {
        stranger.post("/auth/apple", form).await.assert_redirect_to("/sign-in");
    }
    assert_eq!((count("identities").await, revoked(&http).len()), (2, 0));
    let asked = db::table("people").filter(col("delete_at").is_not_null()).count();
    assert_eq!(asked.await.unwrap(), 0);
}

#[laravel::test(app = create)]
async fn the_only_login_and_the_older_one_stay_as_with_every_provider(app: Application) {
    let http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("apple", ANN).await;
    let id = login_id(ANN).await.unwrap().to_string();
    ann.post(&format!("/account/logins/{id}/remove"), &[])
        .await
        .assert_redirect_to(SECURITY);
    assert_says(&ann.get(SECURITY).await, "That’s your only login");
    ann.connect("google", ANN).await;
    let trip = ann.leave_for("apple", &[("for", "disconnect"), ("login", &id)]).await;
    ann.arrive("apple", &trip.answer(ANN)).await;
    assert_says(&ann.get(SECURITY).await, "Apple can’t be disconnected yet");
    // The permission stays with the login.
    assert!(login_id(ANN).await.is_some() && revoked(&http).is_empty());
}

// The whole account.

#[laravel::test(app = create)]
async fn deleting_the_account_takes_the_permission_back_when_it_is_asked_for(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    let page = ann.get(DELETE).await;
    assert_says(&page, "Take back what you allowed at Apple too");
    assert_says(&page, "value=\"delete\"");
    let trip = ann.leave_for("apple", &[("for", "delete")]).await;
    // Another person's login at Apple deletes nothing.
    ann.arrive("apple", &trip.answer(BO)).await.assert_redirect_to(DELETE);
    assert_says(&ann.get(DELETE).await, "Nothing has changed.");
    let trip = ann.leave_for("apple", &[("for", "delete")]).await;
    ann.arrive("apple", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account");
    assert_says(&ann.get("/account").await, "Apple no longer shares anything with us.");
    assert_eq!(revoked(&http).len(), 1);
    assert_eq!(count("people").await, 1);
    app.travel(7.days());
    app.tick("accounts:delete-due").await.unwrap();
    assert_eq!((count("people").await, count("identities").await), (0, 0));
}

#[laravel::test(app = create)]
async fn with_a_lasting_passkey_the_account_goes_at_once(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    app.travel(8.days());
    let mut ann = Browser::new(&app);
    ann.use_passkey(&phone, "sign-in").await.assert_redirect_to("/account");
    assert_says(&ann.get(DELETE).await, "value=\"delete-at-once\"");
    // What Apple says proves nothing here: the passkey did.
    let trip = ann.leave_for("apple", &[("for", "delete-at-once")]).await;
    let page = ann.arrive("apple", &trip.answer(ANN)).await;
    assert_says(&page, "Your account is deleted");
    assert_says(&page, "Apple no longer shares anything with us.");
    assert_eq!((count("people").await, revoked(&http).len()), (0, 1));
    assert_eq!(Mailbox::here().await.open().await.len(), 1);
}

#[laravel::test(app = create)]
async fn deleting_without_apple_says_where_to_take_it_back(app: Application) {
    let http = honest();
    let mut ann = ann(&app).await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    let page = ann.get("/account").await;
    assert_says(&page, "Remove it at Apple");
    assert!(revoked(&http).is_empty());
    // Without a login at Apple there's nothing about it.
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    bo.get(DELETE).await.assert_dont_see("Take back what you allowed");
}
