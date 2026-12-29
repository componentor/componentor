//! Signing in with Apple, and attacks on it (record 0003, Decisions 16, 17, 39 and 41). Leaving Apple is in
//! `apple_leaving.rs`, and what Apple tells us in `apple_notices.rs`.

use crate::support::apple::{NOTICES, create, login_id};
use crate::support::providers::{ANN, BO, Browser, Someone, Trip, form_of, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::{SETTINGS, apple_keys};
use app::sign_in::apple;
use laravel::db::{self, col};
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

const RETURN: &str = "/auth/apple/return";
const NEW_LOGIN: &str = "/sign-in/new-login";

/// Whoever wants into Ann's account.
const MALLORY: Someone = Someone {
    id: 66,
    name: "Mallory",
    email: "mallory@example.com",
    verified: true,
};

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

/// The names in the settings that are kept from this copy of the app.
fn without(names: &[&str], instead: &str) -> Application {
    let settings = apple_keys::settings().into_iter().map(|(name, value)| {
        let value = if names.contains(&name) {
            instead.to_owned()
        } else {
            value
        };
        (name, value)
    });
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_envs(settings)
        .create()
}

// When it's there.

#[tokio::test]
async fn without_all_its_settings_there_is_nothing_about_apple() {
    const FOUR: [&str; 4] = ["APPLE_TEAM_ID", "APPLE_CLIENT_ID", "APPLE_KEY_ID", "APPLE_PRIVATE_KEY"];
    const DAY: &str = "APPLE_WORDS_FROM has no day that has come, after the one in UPDATE_WORDS_FROM";
    let mut cases = vec![
        (without(&FOUR, ""), None),
        (
            without(&FOUR[1..3], " "),
            Some("APPLE_CLIENT_ID is missing, APPLE_KEY_ID is missing".to_owned()),
        ),
        (
            without(&["APPLE_PRIVATE_KEY"], "SECRET"),
            Some("APPLE_PRIVATE_KEY can't be read as the key in Apple's .p8 file".to_owned()),
        ),
        (without(&["APPLE_WORDS_FROM"], ""), Some(DAY.to_owned())),
        (without(&["APPLE_WORDS_FROM"], "2999-01-01"), Some(DAY.to_owned())),
        (without(&["UPDATE_WORDS_FROM"], ""), Some(DAY.to_owned())),
    ];
    for name in FOUR {
        cases.push((without(&[name], ""), Some(format!("{name} is missing"))));
    }
    for (app, trouble) in cases {
        let says = apple::trouble(app.config());
        let expected = trouble.map(|why| format!("nobody can sign in with Apple: {why}"));
        assert_eq!(says, expected);
        app.scope(async || {
            for path in ["/auth/apple", "/auth/apple/callback", NOTICES] {
                app.post(path).form([("for", "sign-in")]).await.assert_status(404);
            }
            app.get(RETURN).await.assert_status(404);
            for path in ["/sign-in", "/privacy", "/terms", "/privacy/no", "/terms/no"] {
                let page = app.get(path).await;
                let at = page
                    .assert_ok()
                    .text()
                    .find("Apple")
                    .map(|at| page.text()[at..].chars().take(200).collect::<String>());
                assert_eq!(at, None, "{path}");
            }
            assert_says(&app.get("/").await, "Apple is planned");
            assert_says(
                &app.get("/llms.txt").await,
                "Sign-in to componentor.com with Apple too.",
            );
            assert_says(&app.get("/security").await, "<b>Not there yet</b>Apple</p>");
        })
        .await;
    }
}

#[laravel::test(app = create)]
async fn once_it_is_on_every_text_says_so(app: Application) {
    assert_eq!(apple::trouble(app.config()), None);
    let page = app.get("/sign-in").await;
    assert_says(&page, "Continue with Apple");
    assert_says(&page, "action=\"/auth/apple\"");
    for path in ["/privacy", "/terms", "/privacy/no", "/terms/no"] {
        assert_says(&app.get(path).await, "Google, GitHub ");
        assert_says(&app.get(path).await, "Apple");
    }
    let home = app.get("/").await;
    assert_says(&home, "with Google, GitHub or Apple");
    home.assert_dont_see("Apple is planned");
    let security = app.get("/security").await;
    assert_says(&security, "Google, GitHub or Apple, and no password at all");
    assert_says(&security, "Signing in with Google, GitHub or Apple");
    security.assert_dont_see_html("<b>Not there yet</b>Apple</p>");
    // On a site of one's own it's still to come.
    assert_says(&security, "A second step, and Google, GitHub and Apple");
    let llms = app.get("/llms.txt").await;
    assert_says(&llms, "Google, GitHub or Apple sign-in");
    llms.assert_dont_see("with Apple too");
    // Apple only posts there, and only the browser comes to the other.
    app.get("/auth/apple/callback").await.assert_status(405);
    app.post(RETURN).await.assert_status(405);
}

// What goes to Apple.

#[laravel::test(app = create)]
async fn people_go_to_apple_with_what_it_asks_for_and_no_more(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    let answer = ann.post("/auth/apple", &[("for", "sign-in")]).await;
    let location = answer.assert_status(303).header("location").unwrap().to_owned();
    assert!(
        location.starts_with("https://appleid.apple.com/auth/authorize?"),
        "{location}"
    );
    // Apple wants it written like this.
    assert!(location.contains("scope=name%20email"), "{location}");
    let trip = ann.leave("apple", "sign-in").await;
    let query: Vec<_> = trip
        .query
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        query,
        [
            ("client_id", apple_keys::CLIENT_ID),
            ("redirect_uri", "http://localhost/auth/apple/callback"),
            ("response_type", "code"),
            ("response_mode", "form_post"),
            ("scope", "name email"),
            ("state", trip.get("state")),
            ("nonce", trip.get("nonce")),
        ]
    );
    let again = ann.leave("apple", "sign-in").await;
    for name in ["state", "nonce"] {
        assert_eq!(trip.get(name).len(), 43);
        assert_ne!(trip.get(name), again.get(name));
    }
    assert_ne!(trip.get("state"), trip.get("nonce"));
}

/// `honest()` refuses a client secret that isn't exactly as in Decision 39: signed by us, for Apple, for five minutes from now.
#[laravel::test(app = create)]
async fn every_client_secret_is_new(app: Application) {
    let http = honest();
    Browser::new(&app).sign_up("apple", ANN).await;
    app.travel(1.hour());
    Browser::new(&app).sign_in("apple", ANN).await;
    let sent = http.sent();
    let secrets: Vec<_> = sent
        .iter()
        .map(|request| form_of(request)["client_secret"].clone())
        .collect();
    assert_eq!(secrets.len(), 2);
    assert_ne!(secrets[0], secrets[1]);
}

// Coming back.

/// The answer that Apple gives the first time.
fn first_answer(trip: &Trip, someone: Someone, user: &str) -> String {
    let user: String = url::form_urlencoded::byte_serialize(user.as_bytes()).collect();
    format!("{}&user={user}", trip.answer(someone))
}

#[laravel::test(app = create)]
async fn an_account_is_made_with_the_name_that_apple_gives_once(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    // The address in here comes from the browser. Only the one that Apple signed counts.
    let user = r#"{"name":{"firstName":"Ann","lastName":"<b>Example</b>"},"email":"boss@example.com"}"#;
    ann.arrive("apple", &first_answer(&trip, ANN, user))
        .await
        .assert_redirect_to(NEW_LOGIN);
    let page = ann.get(NEW_LOGIN).await;
    assert_says(&page, "ann@example.com");
    page.assert_dont_see("boss@example.com");
    assert!(page.text().contains("&lt;b&gt;Example") && !page.text().contains("<b>Example"));
    ann.create().await.assert_redirect_to("/account");
    let name: Option<String> = db::table("people").value("name").await.unwrap();
    assert_eq!(name.as_deref(), Some("Ann <b>Example</b>"));
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    // The next time there's no name, and another address opens the same account: only Apple's ID counts.
    let moved = Someone {
        email: "new@example.com",
        ..ANN
    };
    let mut later = Browser::new(&app);
    later.sign_in("apple", moved).await;
    assert_eq!(later.who().await.as_deref(), Some(ANN.email));
    // The same address with another ID doesn't.
    let other = Someone { id: 7, ..ANN };
    let mut stranger = Browser::new(&app);
    stranger
        .go("apple", "sign-in", other)
        .await
        .assert_redirect_to(NEW_LOGIN);
    assert_says(&stranger.get(NEW_LOGIN).await, "You already have an account");
    assert_eq!((stranger.who().await, count("people").await), (None, 1));
}

/// The same address at another provider is no proof either (Decision 17).
#[laravel::test(app = create)]
async fn it_works_like_every_other_login(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;

    // Joining: they come with Apple first, and show that the account is theirs.
    let mut elsewhere = Browser::new(&app);
    elsewhere
        .go("apple", "sign-in", ANN)
        .await
        .assert_redirect_to(NEW_LOGIN);
    let page = elsewhere.get(NEW_LOGIN).await;
    assert_says(&page, "Sign in with Google, then connect Apple");
    let trip = elsewhere.leave("google", "join").await;
    elsewhere
        .arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to(NEW_LOGIN);
    elsewhere
        .post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert!(login_id(ANN).await.is_some());

    // Confirming that it's them, once the fresh check is over.
    app.travel(11.minutes());
    let answer = ann.post("/auth/github", &[("for", "connect")]).await;
    assert!(answer.header("location").unwrap().starts_with("/account/confirm"));
    let page = ann.get("/account/confirm").await;
    assert_says(&page, "Continue with Apple");
    // Somebody else at the same computer.
    ann.go("apple", "confirm", BO).await;
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    let answer = ann.post("/account/data", &[]).await;
    assert!(answer.header("location").unwrap().starts_with("/account/confirm"));
    ann.go("apple", "confirm", ANN).await;
    ann.post("/account/data", &[]).await.assert_ok();

    // Two accounts that turn out to be one person's: the empty one can go.
    let mut other = Browser::new(&app);
    other.sign_up("apple", BO).await;
    ann.connect("apple", BO).await.assert_redirect_to(NEW_LOGIN);
    assert_says(
        &ann.get(NEW_LOGIN).await,
        "This login opens another account, which is empty.",
    );
    ann.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(
        (other.who().await, count("people").await, count("identities").await),
        (None, 1, 3)
    );
}

#[laravel::test(app = create)]
async fn a_blocked_login_at_apple_opens_no_new_account(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut cy = staff(&app, CY).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("apple", BO).await;
    cy.block(id_of(BO.email).await).await;
    assert_eq!(bo.who().await, None);
    bo.go("apple", "sign-in", BO).await;
    bo.get("/account").await.assert_redirect_to("/account/blocked");
    assert_says(&bo.get("/account/blocked").await, "blocked");
    // They can still leave. The login stays blocked for a year.
    app.travel(8.days());
    bo.go("apple", "sign-in", BO).await;
    let trip = bo.leave_for("apple", &[("for", "delete")]).await;
    bo.arrive("apple", &trip.answer(BO)).await;
    app.travel(8.days());
    app.tick("accounts:delete-due").await.unwrap();
    let mut again = Browser::new(&app);
    again.go("apple", "sign-in", BO).await.assert_redirect_to(NEW_LOGIN);
    assert_says(&again.get(NEW_LOGIN).await, "This login is blocked");
}

#[laravel::test(app = create)]
async fn a_hidden_address_is_as_good_as_any(app: Application) {
    let _http = honest();
    let hidden = Someone {
        email: "dpdcnf87nu@privaterelay.appleid.com",
        ..ANN
    };
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let mut claims = trip.claims(hidden);
    claims["is_private_email"] = "true".into();
    ann.arrive("apple", &trip.answer_with(&claims))
        .await
        .assert_redirect_to(NEW_LOGIN);
    ann.create().await.assert_redirect_to("/account");
    let name: Option<String> = db::table("people").value("name").await.unwrap();
    assert_eq!(
        (ann.who().await.as_deref(), name.as_deref()),
        (Some(hidden.email), Some("You"))
    );
}

#[laravel::test(app = create)]
async fn without_a_verified_address_there_is_no_account(app: Application) {
    let _http = honest();
    let unsure = Someone { verified: false, ..ANN };
    let mut ann = Browser::new(&app);
    ann.go("apple", "sign-in", unsure).await.assert_redirect_to(NEW_LOGIN);
    let page = ann.get(NEW_LOGIN).await;
    assert_says(&page, "Verify your email address first");
    ann.create().await;
    // A managed account can have none at all.
    let trip = ann.leave("apple", "sign-in").await;
    let mut claims = trip.claims(ANN);
    claims.as_object_mut().unwrap().remove("email");
    ann.arrive("apple", &trip.answer_with(&claims)).await;
    ann.create().await;
    assert_eq!((ann.who().await, count("people").await), (None, 0));
}

#[laravel::test(app = create)]
async fn cancelling_there_changes_nothing(app: Application) {
    let http = honest();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let answer = format!("error=user_cancelled_authorize&state={}", trip.get("state"));
    let answer = ann.arrive("apple", &answer).await;
    assert_says(
        &ann.follow(&answer).await,
        "You cancelled at Apple. Nothing has changed.",
    );
    // Any other error, also with a code, is no way in.
    for error in ["server_error&error_description=SECRET", ""] {
        let trip = ann.leave("apple", "sign-in").await;
        let answer = ann
            .arrive("apple", &format!("{}&error={error}", trip.answer(ANN)))
            .await;
        let page = ann.follow(&answer).await;
        assert_says(&page, "Apple didn’t answer as it should");
        page.assert_dont_see("SECRET");
    }
    assert_eq!(ann.who().await, None);
    http.assert_nothing_sent();
}

// Attacks on the address that Apple posts to.

/// Whatever is posted, whoever posts it gets the same answer, no cookie, and nothing is stored.
#[laravel::test(app = create)]
async fn the_address_that_apple_posts_to_signs_nobody_in(app: Application) {
    let http = honest();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let before = (count("sessions").await, count("pending_sign_ins").await);
    // `post_back` checks the answer: always the same, and never a cookie.
    let stranger = Browser::new(&app);
    let code = trip.code(&trip.claims(ANN));
    for form in [
        String::new(),
        "state=".to_owned(),
        "a=b&&=".to_owned(),
        format!("code={code}"),
        format!("code={code}&state=made-up"),
        format!("code={code}&state={}", trip.get("nonce")),
        format!("code={code}&state={}", trip.get("state").to_uppercase()),
    ] {
        stranger.post_back(&form).await;
    }
    let replies = db::table("pending_sign_ins").filter(col("reply").is_not_null());
    assert_eq!(replies.count().await.unwrap(), 0);

    // The real one changes no session either, even if a browser sends the cookie.
    let cookie = ann.cookie.clone().unwrap();
    let form = trip.answer(ANN);
    let form: Vec<_> = url::form_urlencoded::parse(form.as_bytes()).into_owned().collect();
    let answer = app
        .post("/auth/apple/callback")
        .header("cookie", &cookie)
        .form(&form)
        .await;
    answer.assert_redirect_to(RETURN).assert_header_missing("set-cookie");
    assert_eq!(ann.who().await, None);
    assert_eq!((count("sessions").await, count("pending_sign_ins").await), before);
    http.assert_nothing_sent();

    let long = "x".repeat(apple::LONGEST_REPLY);
    app.post("/auth/apple/callback")
        .form([("state", &long)])
        .await
        .assert_status(413);
}

#[laravel::test(app = create)]
async fn what_apple_sent_is_kept_so_that_nobody_can_read_it(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let user = r#"{"name":{"firstName":"Annabella"}}"#;
    ann.post_back(&first_answer(&trip, ANN, user)).await;
    let rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    let text = format!("{:?}", rows["pending_sign_ins"]);
    for secret in [
        trip.get("state"),
        trip.get("nonce"),
        &trip.code(&trip.claims(ANN)),
        "Annabella",
    ] {
        for (table, rows) in &rows {
            assert!(!format!("{rows:?}").contains(secret), "{table}");
        }
    }
    assert!(text.len() > 200, "{text}");
    // Read once, and then it's gone.
    ann.get(RETURN).await.assert_redirect_to(NEW_LOGIN);
    assert_eq!(count("pending_sign_ins").await, 0);
}

/// Mallory signs in at Apple, and wants Ann to end up in Mallory's account, or the other way round.
#[laravel::test(app = create)]
async fn a_reply_only_counts_in_the_browser_that_asked(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("apple", ANN).await;
    Browser::new(&app).sign_up("apple", MALLORY).await;

    // Mallory's reply through Ann's browser, which is at the sign-in page, or has never been here.
    let mut mallory = Browser::new(&app);
    let mut ann = Browser::new(&app);
    let hers = ann.leave("apple", "sign-in").await;
    let theirs = mallory.leave("apple", "sign-in").await;
    ann.arrive("apple", &theirs.answer(MALLORY))
        .await
        .assert_redirect_to("/account");
    assert_eq!(ann.who().await, None);
    let mut new = Browser::new(&app);
    let answer = new.get(RETURN).await;
    answer.assert_status(303);
    assert_eq!((new.who().await, new.cookie), (None, None));

    let theirs = mallory.leave("apple", "sign-in").await;
    // Mallory's code with the `state` of Ann's browser, and Ann's code with the `state` of Mallory's: the nonce tells.
    let swapped = |trip: &Trip, code: &str| format!("code={code}&state={}", trip.get("state"));
    let hers_now = ann.leave("apple", "sign-in").await;
    ann.arrive("apple", &swapped(&hers_now, &theirs.code(&theirs.claims(MALLORY))))
        .await;
    mallory
        .arrive("apple", &swapped(&theirs, &hers.code(&hers.claims(ANN))))
        .await;
    for browser in [&mut ann, &mut mallory] {
        assert_says(&browser.get("/sign-in").await, "Apple didn’t answer as it should");
        assert_eq!(browser.who().await, None);
    }
}

#[laravel::test(app = create)]
async fn a_reply_counts_once(app: Application) {
    let http = honest();
    Browser::new(&app).sign_up("apple", ANN).await;
    let sent = http.sent().len();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let answer = trip.answer(ANN);
    // The first one stays, whatever comes after it.
    ann.post_back(&answer).await;
    ann.post_back(&trip.answer(MALLORY)).await;
    ann.post_back(&format!("error=user_cancelled_authorize&state={}", trip.get("state")))
        .await;
    let before = ann.clone();
    ann.get(RETURN).await.assert_redirect_to("/account");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    // All of it again, in the same browser and in a copy of it from before.
    for mut browser in [ann.clone(), before] {
        browser.arrive("apple", &answer).await;
    }
    ann.get("/account/details").await.assert_ok();
    assert_eq!(http.sent().len(), sent + 1);
    assert_eq!(count("pending_sign_ins").await, 0);
}

#[laravel::test(app = create)]
async fn a_reply_counts_for_ten_minutes(app: Application) {
    let http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("apple", "sign-in").await;
    let mut late = Browser::new(&app);
    let late_trip = late.leave("apple", "sign-in").await;
    app.travel((10 * 60 - 1).seconds());
    ann.arrive("apple", &trip.answer(ANN))
        .await
        .assert_redirect_to(NEW_LOGIN);
    late.post_back(&late_trip.answer(ANN)).await;
    let sent = http.sent().len();
    app.travel(1.second());
    let answer = late.get(RETURN).await;
    assert_says(&late.follow(&answer).await, "That sign-in was too old");
    assert_eq!(http.sent().len(), sent);

    // The forgotten ones go away.
    late.leave("apple", "sign-in").await;
    app.travel((10 * 60 - 1).seconds());
    app.tick("apple:clean-up-waiting").await.unwrap();
    assert_eq!(count("pending_sign_ins").await, 1);
    app.travel(1.second());
    app.tick("apple:clean-up-waiting").await.unwrap();
    assert_eq!(count("pending_sign_ins").await, 0);
}

#[laravel::test(app = create)]
async fn an_id_token_must_be_ours_in_every_part(app: Application) {
    let _http = honest();
    let now = laravel::now().timestamp().as_second();
    for (number, (name, value)) in [
        ("iss", json!("https://accounts.google.com")),
        ("aud", json!("example.someone.else")),
        ("aud", json!([apple_keys::CLIENT_ID, "example.someone.else"])),
        ("exp", json!(now - 1)),
        ("nonce", json!("another")),
        ("nonce", Value::Null),
        ("sub", json!("")),
        ("sub", Value::Null),
    ]
    .into_iter()
    .enumerate()
    {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 0, 0, u8::try_from(number).unwrap()].into();
        let trip = browser.leave("apple", "sign-in").await;
        let mut claims = trip.claims(ANN);
        claims[name] = value.clone();
        let answer = browser.arrive("apple", &trip.answer_with(&claims)).await;
        assert_says(&browser.follow(&answer).await, "Apple didn’t answer as it should");
        browser.create().await;
        assert_eq!(
            (browser.who().await, count("people").await),
            (None, 0),
            "{name}: {value}"
        );
    }
}

#[laravel::test(app = create)]
async fn an_answer_that_makes_no_sense_signs_nobody_in(app: Application) {
    for (number, reply) in [
        client::response().status(500).body("SECRET"),
        client::response()
            .status(400)
            .json(json!({ "error": "invalid_client" })),
        client::response()
            .status(302)
            .header("location", "https://evil.example/"),
        client::response().body("<html>"),
        client::response().json(json!({ "id_token": "a.b.c", "refresh_token": "x" })),
        client::response().json(json!({ "refresh_token": "x" })),
    ]
    .into_iter()
    .enumerate()
    {
        let http = client::fake().with("*", reply);
        let mut browser = Browser::new(&app);
        browser.ip = [10, 0, 1, u8::try_from(number).unwrap()].into();
        let answer = browser.go("apple", "sign-in", ANN).await;
        assert_says(&browser.follow(&answer).await, "Apple didn’t answer as it should");
        assert_eq!(browser.who().await, None);
        assert_eq!(http.sent().len(), 1);
    }
}
