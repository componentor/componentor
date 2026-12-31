//! Signing in with an account at componentor.com (record 0011, Decision 2). The control plane has tests of its own for
//! what it answers, and `crates/control-plane/tests/browser/hosting` runs both together.

use app::people::links::Purpose;
use componentor_accounts::session::hash;
use laravel::db::{self, col, values};
use laravel::http::client::{self, HttpFake, Request};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use super::support::*;

const SITE: &str = "018f0000-0000-7000-8000-00000000000a";
const START: &str = "/dashboard/sign-in/componentor";
const BACK: &str = "/dashboard/sign-in/componentor/back";
const CODE: &str = "acodeacodeacodeacodeacodeacodeacodeacodeaco";
const BUTTON: &str = "Continue with componentor.com";

/// A site that has an account over there.
fn hosted() -> Application {
    app::testing::configure()
        .with_envs([
            ("SIGN_IN_FROM", "https://there.example"),
            ("SIGN_IN_ASKS", "http://inside.example"),
            ("SIGN_IN_SITE", SITE),
        ])
        .create()
}

/// What is said over there about whoever comes with [`CODE`].
fn says(answer: Value) -> HttpFake {
    client::fake()
        .with("http://inside.example/hosting/sign-ins", move |request: &Request| {
            let asked = request.data();
            if asked["code"] == CODE && asked["site"] == SITE {
                client::response().json(answer.clone())
            } else {
                client::response().status(404)
            }
        })
        .prevent_stray_requests()
}

fn someone(account: Uuid, (name, email): (&str, &str), proved_at: Option<i64>) -> Value {
    json!({
        "person": account, "name": name, "email": email, "title": "The Shop", "language": "nb", "proved_at": proved_at,
    })
}

async fn now(app: &Application) -> i64 {
    app.scope(async || laravel::now().timestamp().as_second()).await
}

/// Go there, and give what the browser would come back with.
async fn leave(browser: &mut Browser<'_>, start: &str) -> (String, String) {
    let answer = browser.get(start).await;
    let there = answer.header("location").unwrap().to_owned();
    let rest = there
        .strip_prefix(&format!(
            "https://there.example/account/sites/{SITE}/sign-in?challenge="
        ))
        .unwrap_or_else(|| panic!("{there}"));
    let (challenge, rest) = rest.split_once("&state=").unwrap();
    let state = rest.split('&').next().unwrap();
    assert_eq!(rest.ends_with("&fresh=true"), start.contains("confirm"), "{there}");
    (challenge.to_owned(), format!("{BACK}?code={CODE}&state={state}"))
}

async fn come(browser: &mut Browser<'_>) -> TestResponse {
    let (_, back) = leave(browser, START).await;
    browser.get(&back).await
}

#[laravel::test]
async fn a_site_without_an_account_there_does_not_know_the_word(app: Application) {
    let mut ann = ann(&app).await;
    for path in [START.to_owned(), format!("{BACK}?code={CODE}&state=a")] {
        ann.get(&path).await.assert_not_found();
    }
    ann.get("/dashboard").await.assert_ok().assert_dont_see("/account\"");
    let mut other = ann.another();
    other
        .get("/dashboard/sign-in")
        .await
        .assert_ok()
        .assert_dont_see(BUTTON);
}

#[laravel::test(app = hosted)]
async fn whoever_made_the_site_there_sets_it_up_by_coming(app: Application) {
    let ann_there = uuid7();
    let http = says(someone(ann_there, ANN, Some(now(&app).await - 30)));
    let mut ann = Browser::new(&app).await;
    ann.get("/dashboard/setup")
        .await
        .assert_see(BUTTON)
        .assert_dont_see("componentor-server setup");

    let (challenge, back) = leave(&mut ann, START).await;
    let before = ann.cookie.clone();
    ann.get(&back).await.assert_redirect_to("/dashboard");
    assert_ne!(ann.cookie, before, "signing in gives a new token");
    http.assert_sent(|request| {
        let secret = request.data()["secret"].as_str().unwrap().to_owned();
        hash(&secret) == challenge && request.url() == "http://inside.example/hosting/sign-ins"
    });
    // In the language that was chosen over there.
    let home = ann.get("/dashboard").await;
    home.assert_see("Nettstedet ditt er klart.").assert_see("The Shop");
    home.assert_dont_see("Du har ingen passnøkkel");
    // And the way back to the account.
    home.assert_see("href=\"https://there.example/account\"")
        .assert_see("Kontoen og nettstedene dine");
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    assert_eq!((count("users").await, count("user_identities").await), (1, 1));
    assert_eq!((logged("site_set_up").await, logged("signed_in").await), (1, 1));
    assert_eq!(links_left(Purpose::Setup).await, 0);
    let allowed: bool = db::table("contact").value("allowed").await.unwrap().unwrap_or(false);
    assert!(!allowed, "nobody was asked");

    // The next time it's the same user, and they come out where they wanted to.
    let mut later = Browser::new(&app).await;
    let page = later.get("/dashboard/sign-in?next=/dashboard/users").await;
    page.assert_see(BUTTON);
    let (_, back) = leave(&mut later, &format!("{START}?next=/dashboard/users")).await;
    later.get(&back).await.assert_redirect_to("/dashboard/users");
    assert_eq!(later.who().await.as_deref(), Some("Ann Berg"));
    assert_eq!(count("users").await, 1);
    // Nobody has to go there twice.
    later.get(START).await.assert_redirect_to("/dashboard");
}

#[laravel::test(app = hosted)]
async fn another_account_gets_in_nowhere(app: Application) {
    let mut ann = ann(&app).await;
    let http = says(someone(uuid7(), ANN, None));
    // Not even with the address of a user: whoever has it there may not be the same person.
    let mut stranger = Browser::new(&app).await;
    let answer = come(&mut stranger).await;
    stranger
        .follow(&answer)
        .await
        .assert_see("That account can’t sign in to this site.");
    assert_eq!(stranger.who().await, None);
    assert_eq!((count("users").await, count("user_identities").await), (1, 0));
    http.assert_sent_count(1);
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
}

#[laravel::test(app = hosted)]
async fn a_link_with_a_code_works_only_in_the_browser_that_left(app: Application) {
    let http = says(someone(uuid7(), ANN, None));
    let mut ann = Browser::new(&app).await;
    let (_, back) = leave(&mut ann, START).await;
    // Someone who is sent the link would otherwise be signed in as somebody else without knowing.
    let mut other = Browser::new(&app).await;
    let answer = other.get(&back).await;
    other.follow(&answer).await;
    let (challenge, _) = leave(&mut other, START).await;
    other.get(&back).await;
    assert_eq!(count("users").await, 0);
    // The code is used up, so that nobody else can do anything with it either. That takes no secret of anybody's.
    http.assert_sent_count(2);
    http.assert_not_sent(|request| hash(request.data()["secret"].as_str().unwrap()) == challenge);
    // Nobody can make the site ask about just anything.
    other.get(&back.replace(CODE, "short")).await;
    http.assert_sent_count(2);

    // One try for each time they leave, whatever came of it.
    let wrong = back.replace(CODE, "wrong");
    ann.get(&wrong).await;
    http.assert_sent_count(3);
    ann.get(&back).await;
    assert_eq!(ann.who().await, None);
    assert_eq!((count("setup").await, count("users").await), (0, 0));
}

#[laravel::test(app = hosted)]
async fn an_answer_that_makes_no_sense_signs_nobody_in(app: Application) {
    let good = someone(uuid7(), ANN, None);
    let with = |key: &str, value: Value| {
        let mut answer = good.clone();
        answer[key] = value;
        answer
    };
    for answer in [
        json!([]),
        json!({ "person": SITE }),
        with("person", json!("1")),
        with("email", json!("nobody")),
        with("title", json!("")),
        with("name", json!("a".repeat(6000))),
        with("language", json!("xx")),
    ] {
        let _http = says(answer.clone());
        let mut ann = Browser::new(&app).await;
        let answered = come(&mut ann).await;
        let page = ann.follow(&answered).await;
        page.assert_see("That didn’t work, or it took too long.")
            .assert_see(BUTTON);
        assert_eq!((count("setup").await, count("users").await), (0, 0), "{answer}");
    }
}

#[laravel::test(app = hosted)]
async fn it_works_as_a_check_when_there_is_nothing_better(app: Application) {
    let account = uuid7();
    let mut ann = Browser::new(&app).await;
    {
        // They signed in there last week.
        let _http = says(someone(account, ANN, None));
        come(&mut ann).await.assert_redirect_to("/dashboard");
    }
    let page = ann.get("/dashboard/profile/passkeys/new").await;
    page.assert_redirect_to("/dashboard/confirm?next=/dashboard/profile/passkeys/new");
    let page = ann.get("/dashboard/confirm?next=/dashboard/profile/passkeys/new").await;
    page.assert_see("Bekreft med componentor.com")
        .assert_dont_see("componentor-server login");
    let check = format!("{START}?confirm=true&next=/dashboard/profile/passkeys/new");

    // Another account doesn't do, and neither does one that wasn't checked over there.
    for (who, at) in [(uuid7(), Some(now(&app).await)), (account, None)] {
        let _http = says(someone(who, ANN, at));
        let (_, back) = leave(&mut ann, &check).await;
        ann.get(&back).await;
        ann.get("/dashboard/profile/passkeys/new").await.assert_status(303);
    }
    // Its clock is a little ahead of ours.
    let _http = says(someone(account, ANN, Some(now(&app).await + 2)));
    let (_, back) = leave(&mut ann, &check).await;
    ann.get(&back)
        .await
        .assert_redirect_to("/dashboard/profile/passkeys/new");
    ann.get("/dashboard/profile/passkeys/new").await.assert_ok();
    assert_eq!(logged("confirmed").await, 1);
    app.travel(11.minutes());
    ann.get("/dashboard/profile/passkeys/new").await.assert_status(303);
}

#[laravel::test(app = hosted)]
async fn a_user_who_was_removed_does_not_come_back_this_way(app: Application) {
    let account = uuid7();
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "administrator").await;
    let bo_here = id_of(&app, BO.1).await;
    let row = values! {
        id: uuid7(), version: 1, clocks: json!({}), user_id: bo_here, provider: "componentor",
        subject: account.to_string(), created_at: laravel::now(), updated_at: laravel::now(),
    };
    db::table("user_identities").insert(row).await.unwrap();
    let _http = says(someone(account, BO, None));
    let mut later = Browser::new(&app).await;
    come(&mut later).await.assert_redirect_to("/dashboard");
    assert_eq!(later.who().await.as_deref(), Some("Bo"));

    ann.post(&format!("/dashboard/users/{bo_here}/remove"), &[])
        .await
        .assert_status(303);
    assert_eq!((bo.who().await, later.who().await), (None, None));
    assert_eq!(
        db::table("user_identities")
            .filter(col("user_id").eq(bo_here))
            .count()
            .await
            .unwrap(),
        0
    );
    come(&mut later).await;
    assert_eq!(later.who().await, None);
}

#[laravel::test(app = hosted)]
async fn guessing_ends_but_coming_back_does_not(app: Application) {
    app.freeze_second();
    let _http = says(someone(uuid7(), ANN, None));
    let mut ann = Browser::new(&app).await;
    for _ in 0..62 {
        let mut browser = Browser::new(&app).await;
        come(&mut browser).await.assert_redirect_to("/dashboard");
    }
    for _ in 0..60 {
        let (_, back) = leave(&mut ann, START).await;
        ann.get(&back.replace(CODE, "wrong")).await.assert_status(303);
    }
    let (_, back) = leave(&mut ann, START).await;
    ann.get(&back.replace(CODE, "wrong")).await.assert_status(429);
}

/// Any page on the internet can make a browser ask for this address, as with pictures.
#[laravel::test(app = hosted)]
async fn another_page_cannot_lock_somebody_out(app: Application) {
    app.freeze_second();
    let http = says(someone(uuid7(), ANN, None));
    for _ in 0..70 {
        let mut hidden = Browser::new(&app).await;
        hidden.get(&format!("{BACK}?code={CODE}&state=y")).await;
    }
    // Nor does it make the site ask without end.
    http.assert_sent_count(10);
    come(&mut Browser::new(&app).await)
        .await
        .assert_redirect_to("/dashboard");
}
