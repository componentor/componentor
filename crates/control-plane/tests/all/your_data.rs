//! Accepting the terms, and what people can do with their data: correct it, download it and delete it
//! (record 0003, Decisions 29, 30 and 44, and build step 11).

use std::collections::{BTreeMap, BTreeSet};

use crate::support::authenticator::{Device, RECOVERY};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use app::audit::{self, Action, By};
use app::passkeys;
use app::people::{self, MOST_LOGINS};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

/// Until the setting `COUNTING_WORDS_FROM` says otherwise.
const TERMS_VERSION: &str = "2026-12-23";

const DETAILS: &str = "/account/details";
const DATA: &str = "/account/data";
const DELETE: &str = "/account/delete";

/// What the page sends when it says that the account is deleted at once.
const AT_ONCE: &[(&str, &str)] = &[("at_once", "true")];

/// Ann's login at GitHub, with another address.
const WORK: Someone = Someone {
    id: 5,
    email: "work@example.com",
    ..ANN
};

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

async fn person(email: &str) -> Uuid {
    let id = db::table("people").filter(col("email").eq(email)).value("id").await;
    id.unwrap().expect("the person exists")
}

async fn login(person: Uuid, provider: &str) -> Uuid {
    let id = db::table("identities")
        .filter(col("person_id").eq(person) & col("provider").eq(provider))
        .value("id")
        .await;
    id.unwrap().expect("the login exists")
}

/// Everything in the database, as text.
async fn database() -> BTreeMap<String, Vec<Vec<Option<String>>>> {
    componentor_migrations::testing::rows(&db::default_connection().unwrap()).await
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

// The terms.

#[laravel::test(app = create)]
async fn creating_an_account_accepts_the_terms_that_were_shown(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.go("google", "sign-in", ANN).await;
    let page = ann.get("/sign-in/new-login").await.text();
    let line = page.find("By creating an account you accept the").unwrap();
    let button = page.find(">Create an account</button>").unwrap();
    assert!(line < button);
    let between = &page[line..button];
    for says in ["href=\"/terms\"", "href=\"/privacy\"", "at least 18"] {
        assert!(between.contains(says), "{says} isn't in {between}");
    }
    // It's information, and nobody has to agree to it.
    assert!(!page.contains("type=\"checkbox\""));

    // A page from before the terms changed, or a request that never saw them.
    for form in [&[][..], &[("terms", "")], &[("terms", "2020-01-01")]] {
        ann.post("/sign-in/new-login/create", form)
            .await
            .assert_redirect_to("/sign-in/new-login");
        assert_says(&ann.get("/sign-in/new-login").await, "have just changed");
        assert_eq!((count("people").await, count("accepted_terms").await), (0, 0));
    }

    ann.create().await.assert_redirect_to("/account");
    let accepted = app::terms::accepted(person(ANN.email).await).await?;
    assert_eq!(accepted.len(), 1);
    assert_eq!(accepted[0].version, TERMS_VERSION);
    assert_eq!(
        accepted[0].accepted_at.as_second(),
        laravel::now().timestamp().as_second()
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn the_account_page_knows_which_terms_were_accepted(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    Browser::new(&app).sign_up("google", BO).await;
    let page = ann.get("/account/details").await;
    assert_says(&page, &format!("in version {TERMS_VERSION}."));
    page.assert_dont_see("There’s a newer version");

    // The terms have changed since Ann accepted them. What Bo accepted says nothing about her.
    let hers = db::table("accepted_terms").filter(col("person_id").eq(person(ANN.email).await));
    hers.clone().update(values! { version: "2020-01-01" }).await?;
    let page = ann.get("/account/details").await;
    assert_says(&page, "in version 2020-01-01. There’s a newer version now.");

    hers.delete().await?;
    let page = ann.get("/account/details").await;
    assert_says(&page, "We have no note that you accepted");
    Ok(())
}

#[laravel::test(app = create)]
async fn anyone_can_read_the_terms_and_the_policy(app: Application) {
    for (path, title, lang, others) in [
        ("/terms", "Terms of service", "en", ["/terms/no", "/privacy"]),
        ("/privacy", "Privacy policy", "en", ["/privacy/no", "/terms"]),
        ("/terms/no", "Vilkår for bruk", "nb", ["/terms", "/privacy/no"]),
        ("/privacy/no", "Personvernerklæring", "nb", ["/privacy", "/terms/no"]),
    ] {
        let page = app.get(path).await;
        page.assert_ok()
            .assert_header_missing("set-cookie")
            .assert_header("cache-control", "no-store")
            .assert_header("x-frame-options", "DENY")
            .assert_header_contains("content-security-policy", "default-src 'self'");
        assert_says(&page, &format!("<h1>{title}</h1>"));
        assert_says(&page, &format!("<html lang=\"{lang}\">"));
        page.assert_dont_see("Not published yet")
            .assert_dont_see("Ikke publisert");
        for other in others {
            assert_says(&page, &format!("href=\"{other}\""));
        }
        assert_says(
            &page,
            &format!("<link rel=\"canonical\" href=\"https://componentor.com{path}\">"),
        );
        for never in ["ga.js", "style=", "src=\"http", "&lt;"] {
            page.assert_dont_see(never);
        }
    }
    assert_says(&app.get("/terms").await, &format!("Version {TERMS_VERSION}"));
    assert_says(&app.get("/terms/no").await, &format!("Versjon {TERMS_VERSION}"));
    // The public pages lead to it, in the header and in the menu.
    for path in ["/", "/download"] {
        let page = app.get(path).await;
        page.assert_header_missing("set-cookie");
        assert_eq!(page.text().matches("href=\"/sign-in\"").count(), 2, "{path}");
    }
    app.get("/").await.assert_see("You can already create an account");
    let page = Browser::new(&app).get("/sign-in").await;
    assert_says(&page, "href=\"/terms\"");
    assert_says(&page, "href=\"/privacy\"");
}

fn from_the_new_year() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_env("COUNTING_WORDS_FROM", "2027-01-05")
        .create()
}

/// The words about counting installations, and what people accept, change on the day in the setting.
#[laravel::test(app = from_the_new_year)]
async fn new_words_apply_from_their_day(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.travel_to("2027-01-04T23:59:00Z".parse::<laravel::time::Timestamp>()?);
    let texts = async || {
        let mut all = Vec::new();
        for path in ["/terms", "/privacy", "/terms/no", "/privacy/no"] {
            all.push(app.get(path).await.text());
        }
        all
    };
    let before = texts().await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    assert_says(&ann.get("/account/details").await, "in version 2026-12-23.");
    // Bo reads the old ones, and creates the account when they are over.
    let mut bo = Browser::new(&app);
    bo.go("google", "sign-in", BO).await;
    assert_says(&bo.get("/sign-in/new-login").await, "value=\"2026-12-23\"");

    app.travel(1.minutes());
    let after = texts().await;
    for (before, after) in before.iter().zip(&after) {
        assert!(before.contains("2026") && !before.contains("COMPONENTOR_CONTACT"));
        assert!(after.contains("5 January 2027") || after.contains("5. januar 2027"));
    }
    assert!(after[0].contains("Version 2027-01-05") && after[2].contains("Versjon 2027-01-05"));
    assert!(after[1].contains("COMPONENTOR_CONTACT=off") && after[3].contains("COMPONENTOR_CONTACT=off"));
    assert_says(
        &ann.get("/account/details").await,
        "in version 2026-12-23. There’s a newer version now.",
    );
    bo.post("/sign-in/new-login/create", &[("terms", "2026-12-23")])
        .await
        .assert_redirect_to("/sign-in/new-login");
    assert_says(&bo.get("/sign-in/new-login").await, "have just changed");
    bo.create().await.assert_redirect_to("/account");
    let accepted = app::terms::accepted(person(BO.email).await).await?;
    assert_eq!(accepted[0].version, "2027-01-05");
    Ok(())
}

fn with_the_words_about_updates() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_envs([
            ("COUNTING_WORDS_FROM", "2026-12-25"),
            ("UPDATE_WORDS_FROM", "2026-12-28"),
        ])
        .create()
}

/// Two changes within three days. The second one is only in the policy, and nobody has to do anything.
#[laravel::test(app = with_the_words_about_updates)]
async fn the_policy_before_stays_readable_when_the_next_one_applies(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.travel_to("2026-12-27T23:59:00Z".parse::<laravel::time::Timestamp>()?);
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let before = app.get("/privacy").await;
    before
        .assert_see("Valid from 25 December 2026")
        .assert_dont_see("COMPONENTOR_UPDATES")
        .assert_dont_see("version before this one");
    let old = ["/privacy/2026-12-25", "/privacy/no/2026-12-25", "/terms/2026-12-23"];
    for path in old {
        assert_eq!(app.get(path).await.status(), 404, "{path}");
    }

    app.travel(1.minutes());
    app.get("/privacy")
        .await
        .assert_see("Valid from 28 December 2026")
        .assert_see("COMPONENTOR_UPDATES=off")
        .assert_see(r#"href="/privacy/2026-12-25">The version before this one, from 25 December 2026"#);
    app.get("/privacy/no")
        .await
        .assert_see("Gjelder fra 28. desember 2026")
        .assert_see(r#"href="/privacy/no/2026-12-25">Versjonen før denne, fra 25. desember 2026"#);
    app.get(old[0])
        .await
        .assert_ok()
        .assert_see("Valid from 25 December 2026")
        .assert_see("It applied until 28 December 2026.")
        .assert_dont_see("COMPONENTOR_UPDATES");
    app.get(old[1])
        .await
        .assert_ok()
        .assert_see("Den gjaldt til 28. desember 2026.");
    app.get(old[2]).await.assert_ok().assert_see("Version 2026-12-23");
    for path in [
        "/privacy/2026-12-28",
        "/privacy/2026-12-24",
        "/privacy/nothing",
        "/terms/2026-12-25",
    ] {
        assert_eq!(app.get(path).await.status(), 404, "{path}");
    }
    // The terms are the ones that she accepted.
    let account = ann.get("/account/details").await.text();
    assert!(account.contains("in version 2026-12-25.") && !account.contains("There’s a newer version now"));
    Ok(())
}

// Deleting an account.

/// Ann with something in every table.
async fn with_everything(app: &Application) -> (Browser<'_>, Device) {
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    ann.turn_on().await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Private phone").await;
    (ann, phone)
}

#[laravel::test(app = create)]
async fn deleting_an_account_leaves_only_the_log_without_a_name(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, phone) = with_everything(&app).await;
    // The safety period of the first passkey is over.
    app.travel(7.days());
    ann.use_passkey(&phone, "sign-in").await;
    let mut elsewhere = Browser::new(&app);
    elsewhere.use_passkey(&phone, "sign-in").await;
    assert!(elsewhere.who().await.is_some());
    Browser::new(&app).sign_up("google", BO).await;
    let id = person(ANN.email).await;
    let entries = db::table("audit_log").filter(col("person_id").eq(id));
    let before = entries.clone().count().await?;

    // Looking at the page changes nothing.
    let page = ann.get(DELETE).await;
    page.assert_ok();
    for says in [
        "What goes",
        "What stays for a while",
        "12 months",
        "30 days",
        "Backups",
        "nobody can undo it",
    ] {
        assert_says(&page, says);
    }
    assert_eq!(count("people").await, 2);

    let gone = ann.post(DELETE, AT_ONCE).await;
    gone.assert_ok().assert_header("cache-control", "no-store");
    assert_says(&gone, "Your account is deleted");
    assert_eq!(ann.cookie, None);
    assert_eq!((ann.who().await, elsewhere.who().await), (None, None));

    for (table, left) in [
        ("people", 1),
        ("accounts", 1),
        ("memberships", 1),
        ("identities", 1),
        ("accepted_terms", 1),
        ("passkeys", 0),
        ("second_steps", 0),
        ("recovery_codes", 0),
    ] {
        assert_eq!(count(table).await, left, "{table}");
    }
    let everything = format!("{:?}", database().await);
    for never in [ANN.email, WORK.email, "Private phone", "Ann"] {
        assert!(!everything.contains(never), "{never} is still there");
    }
    assert!(everything.contains(BO.email));
    assert_eq!(entries.count().await?, before + 1);
    assert_eq!(logged("account_deleted").await, 1);

    // The logins and the passkey open nothing, and the person can start again.
    let mut later = Browser::new(&app);
    later.ip = [10, 0, 0, 1].into();
    later.use_passkey(&phone, "sign-in").await;
    assert_eq!(later.who().await, None);
    later.sign_up("google", ANN).await;
    assert_ne!(person(ANN.email).await, id);
    Ok(())
}

/// What someone with a stolen login can't do.
#[laravel::test(app = create)]
async fn a_login_is_not_enough_to_delete_an_account_that_has_more(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    app.travel(7.days());

    let mut thief = Browser::new(&app);
    thief.sign_in("google", ANN).await;
    for path in [DELETE, DATA] {
        let first = format!("/account/confirm?next={path}");
        thief.get(path).await.assert_redirect_to(&first);
        thief.post(path, AT_ONCE).await.assert_redirect_to(&first);
        // Signing in once more proves nothing new.
        thief
            .post("/auth/google", &[("for", "confirm"), ("next", path)])
            .await
            .assert_redirect_to(&first);
        thief.post(path, &[]).await.assert_redirect_to(&first);
    }
    assert_eq!((count("people").await, logged("data_downloaded").await), (1, 0));

    thief.use_passkey(&phone, "confirm").await;
    assert_says(&thief.post(DELETE, AT_ONCE).await, "Your account is deleted");
}

#[laravel::test(app = create)]
async fn deleting_and_downloading_need_proof_from_the_last_ten_minutes(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.travel(10.minutes());
    for path in [DELETE, DATA] {
        let first = format!("/account/confirm?next={path}");
        ann.get(path).await.assert_redirect_to(&first);
        ann.post(path, &[]).await.assert_redirect_to(&first);
        assert_says(&ann.get(&first).await, &format!("value=\"{path}\""));
    }
    assert_eq!((count("people").await, logged("data_downloaded").await), (1, 0));

    let trip = ann.leave_for("google", &[("for", "confirm"), ("next", DELETE)]).await;
    ann.arrive("google", &trip.answer(ANN)).await.assert_redirect_to(DELETE);
    app.travel(599.seconds());
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    assert_eq!(logged("deletion_asked").await, 1);
}

#[laravel::test(app = create)]
async fn nobody_else_can_delete_change_or_see_it(app: Application) {
    let _http = honest();
    let (mut old, mut ann) = (Browser::new(&app), Browser::new(&app));
    ann.sign_up("google", ANN).await;
    old.sign_in("google", ANN).await;
    // Every other browser is signed out here.
    ann.turn_on().await;
    for mut browser in [old, Browser::new(&app)] {
        for path in [DELETE, DATA, "/account/details/name", "/account/details/email"] {
            let form = [("name", "Mallory"), ("email", ANN.email)];
            browser.post(path, &form).await.assert_redirect_to("/sign-in");
        }
        for path in [DELETE, DATA, DETAILS] {
            browser.get(path).await.assert_redirect_to("/sign-in");
        }
    }
    // Someone halfway through a sign-in isn't signed in either.
    let mut half = Browser::new(&app);
    half.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/sign-in/second-step");
    half.post(DELETE, &[]).await.assert_redirect_to("/sign-in");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    // And is out once the account waits to be deleted.
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    half.second_step("000000").await.assert_redirect_to("/sign-in");
}

#[laravel::test(app = create)]
async fn the_only_owner_of_an_organization_stays_until_someone_else_is(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let now = laravel::now().timestamp();
    let organization = uuid7();
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "Org", created_at: now })
        .await?;
    for (email, role) in [(ANN.email, "owner"), (BO.email, "admin")] {
        db::table("memberships")
            .insert(values! { account_id: organization, person_id: person(email).await, role: role, created_at: now })
            .await?;
    }
    ann.post(DELETE, &[]).await.assert_redirect_to(DELETE);
    assert_says(&ann.get(DELETE).await, "You can’t delete your account yet");
    assert_eq!(count("people").await, 2);

    // An admin may go. The organization stays.
    bo.post(DELETE, &[]).await.assert_redirect_to("/account");
    app.travel(7.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (1, 2));

    db::table("memberships")
        .insert(values! { account_id: organization, person_id: uuid7(), role: "owner", created_at: now })
        .await?;
    ann.sign_in("google", ANN).await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    app.travel(7.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (0, 1));
    Ok(())
}

// Downloading.

async fn download(browser: &mut Browser<'_>) -> Value {
    let file = browser.post(DATA, &[]).await;
    file.assert_ok();
    serde_json::from_str(&file.text()).unwrap()
}

#[laravel::test(app = create)]
async fn the_file_has_everything_about_the_person_and_no_secret(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.ip = [203, 0, 113, 7].into();
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    let (secret, codes) = ann.turn_on().await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Private phone").await;
    let mut bo = Browser::new(&app);
    bo.ip = [198, 51, 100, 9].into();
    bo.sign_up("google", BO).await;

    assert_says(&ann.get(DATA).await, "Download my data");
    let file = ann.post(DATA, &[]).await;
    file.assert_ok()
        .assert_header("content-type", "application/json")
        .assert_header("content-disposition", "attachment; filename=\"componentor-data.json\"")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("cache-control", "no-store");
    let text = file.text();
    let data: Value = serde_json::from_str(&text)?;
    let id = person(ANN.email).await;
    assert_eq!(data["person"]["id"], json!(id));
    assert_eq!(data["person"]["name"], ANN.name);
    assert_eq!(data["person"]["contact_email"], ANN.email);
    assert_eq!(data["person"]["account_will_be_deleted_at"], Value::Null);
    assert!(data["person"]["got_first_passkey_or_second_step_at"].is_string());
    assert_eq!(data["accounts"][0]["your_role"], "owner");
    assert_eq!(data["accepted_terms"][0]["version"], TERMS_VERSION);
    let logins: Vec<_> = data["logins"].as_array().unwrap().iter().collect();
    assert_eq!(logins.len(), 2);
    assert!(
        logins.iter().any(|login| login["provider"] == "GitHub"
            && login["your_id_there"] == "5"
            && login["email"] == WORK.email)
    );
    assert_eq!(data["passkeys"][0]["name"], "Private phone");
    assert!(data["two_factor_sign_in"]["app_added_at"].is_string());
    assert_eq!(data["recovery_codes"].as_array().unwrap().len(), 10);
    assert_eq!(data["signed_in_browsers"].as_array().unwrap().len(), 1);
    let log = data["security_log"].as_array().unwrap();
    assert_eq!(log[0]["ip_address"], "203.0.113.7");
    assert_eq!(log.last().unwrap()["what_happened"], "data_downloaded");
    let hers = db::table("audit_log").filter(col("person_id").eq(id)).count().await?;
    assert_eq!(u64::try_from(log.len())?, hers);

    // Nothing of anyone else, and nothing that opens the account or helps to guess what does.
    let mut never = vec![
        secret,
        BO.email.to_owned(),
        "198.51.100.9".to_owned(),
        ann.cookie.clone().unwrap().split_once('=').unwrap().1.to_owned(),
    ];
    never.extend(codes);
    let hidden = [
        ("passkeys", "credential"),
        ("passkeys", "credential_hash"),
        ("recovery_codes", "code_hash"),
        ("sessions", "token_hash"),
        ("sessions", "content"),
    ];
    for (table, column) in hidden {
        never.extend(db::table(table).pluck::<String>(column).await?);
    }
    never.extend(
        db::table("second_steps")
            .pluck::<Option<String>>("app_secret")
            .await?
            .into_iter()
            .flatten(),
    );
    never.extend(db::table("rate_limits").pluck::<String>("counted_for").await?);
    for secret in never {
        assert!(!secret.is_empty() && !text.contains(&secret), "{secret} is in the file");
    }

    assert_says(&ann.get("/account").await, "Your data was downloaded");
    Ok(())
}

/// Every table that names a person, with each of its columns. A new one must be in the file
/// (`src/data.rs`), or be left out here with a reason.
#[laravel::test(app = create)]
async fn every_column_is_in_the_file_or_left_out_on_purpose(_app: Application) -> laravel::Result<()> {
    let schema = componentor_migrations::testing::schema(&db::default_connection()?).await;
    let columns = |table: &str| -> BTreeSet<String> {
        schema[table]
            .iter()
            .filter(|described| described.starts_with("Column"))
            .map(|described| {
                described
                    .split("name: \"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    };
    // `person_id` says whose it is, which the file does as a whole.
    let known: BTreeMap<&str, (&str, &str)> = BTreeMap::from([
        (
            "people",
            (
                "id name email created_at last_signed_in_at session_round protected_since delete_at no_way_in_since \
                 told_unused_at",
                "",
            ),
        ),
        ("accounts", ("id kind name created_at two_factor_since", "")),
        ("memberships", ("account_id role created_at", "person_id")),
        // Who else made or used it is about them.
        (
            "invitations",
            (
                "id account_id role created_at expires_at used_at",
                "code_hash invited_by used_by",
            ),
        ),
        // Who is asked at the moment follows from the role.
        (
            "owner_searches",
            ("account_id asked_at until ends_at", "asked_by asks_admins"),
        ),
        ("owner_refusals", ("account_id", "person_id")),
        // Only the version before this one fills and reads it. The next release removes it.
        (
            "ownership_offers",
            ("", "account_id person_id offered_by offered_at expires_at"),
        ),
        (
            "reserving_stops",
            (
                "id account_id reason stopped_at appeal appealed_at appeal_answer appeal_decided_at lift_reason \
                 lifted_at",
                "stopped_by appeal_decided_by lifted_by",
            ),
        ),
        ("accepted_terms", ("version accepted_at", "person_id")),
        (
            "identities",
            (
                "id provider provider_user_id email email_verified connected_at",
                "person_id",
            ),
        ),
        // The key and its hash.
        (
            "passkeys",
            (
                "id name added_at last_used_at counter",
                "person_id credential credential_hash",
            ),
        ),
        // The secret, and which of its codes was the last.
        (
            "second_steps",
            (
                "turned_on_at app_added_at app_last_used_at",
                "person_id app_secret app_last_code",
            ),
        ),
        ("recovery_codes", ("id used_at", "person_id code_hash")),
        // The token's hash, and what pages remember for a moment.
        (
            "sessions",
            (
                "id browser system signed_in_with started_at last_used_at",
                "person_id token_hash content needs_new_token",
            ),
        ),
        (
            "audit_log",
            ("id action target_id provider ip_address happened_at", "person_id"),
        ),
        // Who added and removed them, and which member of staff did something, is about someone else.
        ("staff", ("id added_at removed_at", "person_id added_by removed_by")),
        (
            "bans",
            (
                "id reason banned_at appeal appealed_at appeal_answer appeal_decided_at lift_reason lifted_at",
                // The last one is empty for as long as there's someone who can download anything.
                "person_id banned_by appeal_decided_by lifted_by account_deleted_at",
            ),
        ),
        (
            "site_names",
            (
                "id name account_id reserved_at released_at released_in frozen_in appealed_in had_site",
                "",
            ),
        ),
        // Who made it is about that person. The rest is between us and the program that makes sites.
        (
            "hosted_sites",
            (
                "id name account_id title language wish state made_at changed_at deleted_at",
                "site_name_id made_by round state_round port version copied_at copy_bytes",
            ),
        ),
        // These last for a minute.
        (
            "site_sign_ins",
            ("", "id code_hash site_id person_id challenge proved_at expires_at"),
        ),
        // Only a review that led to something is in the file.
        (
            "name_reviews",
            (
                "id account_id listed_at closed_at reason names_then ban_id",
                "closed_by",
            ),
        ),
        ("name_review_signs", ("review_id sign names accounts times seen_at", "")),
        (
            "name_cases",
            (
                "id account_id review_id reason warned_at email_sent_at email_failed_at seen_at starts_at answer \
                 answered_at decision_reason decided_at appeal appealed_at appeal_answer appeal_decided_at",
                // That there was a complaint is in the file, but not which.
                "complaint_id warned_by decided_by appeal_decided_by",
            ),
        ),
        (
            "name_case_names",
            ("case_id site_name_id name outcome undo_reason undone_at", ""),
        ),
        // It's about the person who complained. What it led to is a case.
        (
            "name_complaints",
            (
                "",
                "id name site_name_id account_id complained_by complaint added_by added_at outcome note case_id \
                 closed_by closed_at",
            ),
        ),
        // The notices are the same for everyone.
        (
            "notices",
            ("", "id title text link changes_link applies_at made_by made_at"),
        ),
        ("closed_notices", ("notice_id closed_at", "person_id")),
        (
            "emails",
            // The text is what the log says too, and the rest is only for sending.
            (
                "address kind made_at sent_at",
                "id person_id content can_wait send_at until tries claim claimed_until",
            ),
        ),
        ("former_addresses", ("address until", "person_id")),
        ("unreachable_addresses", ("address since", "person_id")),
        // When the app last ran.
        ("last_runs", ("", "name ran_at")),
        // What Apple told us lives on in the login, the addresses and the log. This only keeps it from counting twice.
        (
            "apple_notices",
            ("", "notice person_id login_id what happened_at heard_at"),
        ),
        // Until somebody is back from Apple, and for ten minutes at most.
        ("pending_sign_ins", ("", "state_hash reply expires_at")),
        // Hashes of the supplier's own numbers.
        ("email_reports", ("", "event seen_at")),
        // Only about accounts that are gone.
        ("deleted_accounts", ("", "person_id deleted_on")),
        // It belongs to nobody that we know of.
        ("blocked_logins", ("", "login_hash expires_at")),
        // Installations have no accounts, so nobody knows whose they are.
        ("installations", ("", "number version first_day last_day")),
        ("installation_days", ("", "day heard first_heard")),
        // Only keyed hashes, for 24 hours.
        ("rate_limits", ("", "id counted_for tried_at")),
    ]);
    assert_eq!(
        schema.keys().map(String::as_str).collect::<Vec<_>>(),
        known.keys().copied().collect::<Vec<_>>()
    );
    for (table, (in_the_file, left_out)) in known {
        let all: BTreeSet<String> = [in_the_file, left_out]
            .iter()
            .flat_map(|names| names.split_whitespace())
            .map(str::to_owned)
            .collect();
        assert_eq!(columns(table), all, "{table}");
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn five_downloads_a_day_and_each_is_logged(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    for _ in 0..5 {
        download(&mut ann).await;
    }
    ann.post(DATA, &[]).await.assert_status(429);
    assert_eq!(logged("data_downloaded").await, 5);
    // The limit is for each person.
    download(&mut bo).await;

    app.travel((24 * 3600 - 1).seconds());
    ann.go("google", "sign-in", ANN).await;
    ann.post(DATA, &[]).await.assert_status(429);
    app.travel(1.seconds());
    download(&mut ann).await;
}

// The name.

#[laravel::test(app = create)]
async fn a_name_can_be_corrected_and_stays_that_way(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    Browser::new(&app).sign_up("google", BO).await;
    let id = person(ANN.email).await;
    let names = async || -> (String, Vec<String>) {
        let name = db::table("people").filter(col("id").eq(id)).value("name").await;
        let accounts = db::table("accounts").order_by(col("name")).pluck("name").await;
        (name.unwrap().unwrap(), accounts.unwrap())
    };
    let longest = "å".repeat(200);
    for (typed, kept) in [
        ("Åse  O’Neil\n", "Åse O’Neil"),
        ("<script>alert(1)</script>", "<script>alert(1)</script>"),
        ("李小龍", "李小龍"),
        ("\u{202e}Ann\u{200b}", "Ann"),
        (longest.as_str(), longest.as_str()),
    ] {
        ann.post("/account/details/name", &[("name", typed)])
            .await
            .assert_redirect_to(DETAILS);
        let page = ann.get(DETAILS).await;
        assert_says(&page, "Your name is changed.");
        assert!(!page.text().contains("<script>"));
        let (name, accounts) = names().await;
        assert_eq!(name, kept);
        // Their personal account goes by the same name, and Bo's doesn't.
        assert!(
            accounts.contains(&kept.to_owned()) && accounts.contains(&"Bo".to_owned()),
            "{accounts:?}"
        );
    }
    assert_eq!(logged("name_changed").await, 5);

    let too_long = "å".repeat(201);
    for (typed, why) in [
        ("", "Please write a name"),
        (" \t\u{200b}", "Please write a name"),
        (too_long.as_str(), "too long"),
    ] {
        ann.post("/account/details/name", &[("name", typed)]).await;
        assert_says(&ann.get(DETAILS).await, why);
        assert_eq!(names().await.0, longest);
    }
    ann.post("/account/details/name", &[]).await.assert_redirect_to(DETAILS);
    assert_eq!((names().await.0, logged("name_changed").await), (longest.clone(), 5));

    // The provider's name for them doesn't come back with the next sign-in.
    Browser::new(&app).sign_in("google", ANN).await;
    assert_eq!(names().await.0, longest);
    Ok(())
}

// The contact address.

#[laravel::test(app = create)]
async fn the_contact_address_is_one_that_a_login_has_verified(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    // With one address there's nothing to choose.
    ann.get(DETAILS).await.assert_dont_see("type=\"radio\"");
    ann.connect("github", WORK).await;
    let unverified = Someone {
        id: 6,
        email: "unverified@example.com",
        verified: false,
        ..ANN
    };
    ann.connect("github", unverified).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;

    let page = ann.get(DETAILS).await;
    assert_eq!(page.text().matches("type=\"radio\"").count(), 2);
    page.assert_dont_see(unverified.email).assert_dont_see(BO.email);
    for wrong in [unverified.email, BO.email, "typed@example.com", "", "WORK@example.com"] {
        ann.post("/account/details/email", &[("email", wrong)])
            .await
            .assert_redirect_to(DETAILS);
        assert_says(&ann.get(DETAILS).await, "Choose one of the addresses here");
        assert_eq!(ann.who().await.as_deref(), Some(ANN.email), "{wrong:?}");
    }
    assert_eq!(logged("contact_changed").await, 0);

    ann.post("/account/details/email", &[("email", WORK.email)])
        .await
        .assert_redirect_to(DETAILS);
    assert_says(&ann.get(DETAILS).await, "We reach you at work@example.com from now on.");
    assert_eq!(ann.who().await.as_deref(), Some(WORK.email));
    assert_eq!(bo.who().await.as_deref(), Some(BO.email));
    assert_says(&ann.get("/account").await, "The address where we reach you was changed");
    // The same one again is no change.
    ann.post("/account/details/email", &[("email", WORK.email)]).await;
    assert_eq!(logged("contact_changed").await, 1);

    // It needs a fresh check, and a name doesn't.
    app.travel(10.minutes());
    ann.post("/account/details/email", &[("email", ANN.email)])
        .await
        .assert_redirect_to("/account/confirm?next=/account/details");
    ann.post("/account/details/name", &[("name", "Anna")])
        .await
        .assert_redirect_to(DETAILS);
    assert_eq!(ann.who().await.as_deref(), Some(WORK.email));
}

/// Until then the oldest login can't be disconnected.
async fn a_week_later(app: &Application, browser: &mut Browser<'_>, provider: &'static str, someone: Someone) {
    app.travel(7.days());
    browser.sign_in(provider, someone).await;
}

/// Bo has it as his contact address already, although one of Ann's logins has verified it too.
#[laravel::test(app = create)]
async fn an_address_reaches_only_one_account(app: Application) {
    let _http = honest();
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let shared = Someone {
        id: 9,
        email: BO.email,
        ..ANN
    };
    ann.connect("github", shared)
        .await
        .assert_redirect_to("/account/security");
    ann.post("/account/details/email", &[("email", BO.email)]).await;
    assert_says(&ann.get(DETAILS).await, "Another account already uses that address");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    // Nor does it move there by itself. There's no other, so the old one stays.
    a_week_later(&app, &mut ann, "google", ANN).await;
    bo.sign_in("google", BO).await;
    let id = person(ANN.email).await;
    let google = login(id, "google").await;
    ann.post(&format!("/account/logins/{google}/remove"), &[]).await;
    assert_says(&ann.get("/account/security").await, "Google is disconnected.");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    assert_eq!(bo.who().await.as_deref(), Some(BO.email));
    assert_says(&ann.get(DETAILS).await, "which none of your logins has any more");
}

#[laravel::test(app = create)]
async fn a_disconnected_login_takes_its_address_with_it(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    // The oldest other login has no verified address, so it's passed over.
    let unverified = Someone {
        id: 6,
        email: "unverified@example.com",
        verified: false,
        ..ANN
    };
    ann.connect("github", unverified).await;
    ann.connect("google", Someone { id: 7, ..WORK }).await;
    let id = person(ANN.email).await;
    let of_address = async |email: &str| -> Uuid {
        let login = db::table("identities").filter(col("person_id").eq(id) & col("email").eq(email));
        login.value("id").await.unwrap().unwrap()
    };

    a_week_later(&app, &mut ann, "google", ANN).await;
    // Another login goes: the address stays.
    ann.post(
        &format!("/account/logins/{}/remove", of_address(unverified.email).await),
        &[],
    )
    .await;
    ann.get("/account/security")
        .await
        .assert_dont_see("From now on we reach you");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    ann.connect("github", unverified).await;
    ann.post(&format!("/account/logins/{}/remove", of_address(ANN.email).await), &[])
        .await;
    assert_says(
        &ann.get("/account/security").await,
        "From now on we reach you at work@example.com.",
    );
    assert_eq!(ann.who().await.as_deref(), Some(WORK.email));
    assert_eq!(logged("contact_changed").await, 1);

    a_week_later(&app, &mut ann, "google", Someone { id: 7, ..WORK }).await;
    // Only one without a verified address is left. There must be some address, so this one stays.
    ann.post(&format!("/account/logins/{}/remove", of_address(WORK.email).await), &[])
        .await;
    assert_eq!(ann.who().await.as_deref(), Some(WORK.email));
    let page = ann.get(DETAILS).await;
    assert_says(&page, "which none of your logins has any more");
    page.assert_dont_see("type=\"radio\"");
}

/// Someone got in, connected a login of their own and chose its address. Its address at the provider may
/// have changed since, so what counts is what is left.
#[laravel::test(app = create)]
async fn throwing_out_an_intruder_takes_the_contact_address_back(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mallory = Someone {
        id: 66,
        email: "mallory@example.com",
        ..BO
    };
    ann.connect("github", mallory).await;
    ann.post("/account/details/email", &[("email", mallory.email)]).await;
    let moved = Someone {
        email: "moved@example.com",
        ..mallory
    };
    Browser::new(&app).sign_in("github", moved).await;
    assert_eq!(ann.who().await.as_deref(), Some(mallory.email));

    let github = login(person(mallory.email).await, "github").await;
    ann.post(&format!("/account/logins/{github}/remove"), &[]).await;
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
}

// What someone could do again and again.

#[laravel::test(app = create)]
async fn a_name_and_an_address_change_ten_times_a_day_each(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    a_week_later(&app, &mut ann, "google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let id = person(ANN.email).await;
    let name = async || {
        let name = db::table("people").filter(col("id").eq(id)).value("name").await;
        name.unwrap().unwrap_or_else(String::new)
    };
    const NAME: &str = "/account/details/name";
    const EMAIL: &str = "/account/details/email";
    for round in 0..10 {
        let now = format!("Ann {round}");
        // The second one changes nothing, however it's written, so it's neither logged nor counted.
        // Nor is one that can't be.
        for typed in [&now, &format!("  {now} "), "", "Nobody\u{200b}".repeat(50).as_str()] {
            ann.post(NAME, &[("name", typed)]).await.assert_redirect_to(DETAILS);
        }
        let address = [WORK.email, ANN.email][round % 2];
        for chosen in [address, address, "typed@example.com"] {
            ann.post(EMAIL, &[("email", chosen)]).await.assert_redirect_to(DETAILS);
        }
        assert_eq!(ann.who().await.as_deref(), Some(address));
    }
    ann.post(NAME, &[("name", "Ann 9")]).await.assert_redirect_to(DETAILS);
    assert_says(&ann.get(DETAILS).await, "That’s your name already");

    ann.post(NAME, &[("name", "One more")]).await.assert_status(429);
    ann.post(EMAIL, &[("email", WORK.email)]).await.assert_status(429);
    assert_eq!(
        (name().await.as_str(), ann.who().await.as_deref()),
        ("Ann 9", Some(ANN.email))
    );
    assert_eq!(
        (logged("name_changed").await, logged("contact_changed").await),
        (10, 10)
    );
    // The limit is for each person, and what they have already is still no change.
    bo.post(NAME, &[("name", "Bob")]).await.assert_redirect_to(DETAILS);
    ann.post(NAME, &[("name", "Ann 9")]).await.assert_redirect_to(DETAILS);
    ann.post(EMAIL, &[("email", ANN.email)])
        .await
        .assert_redirect_to(DETAILS);

    // Someone who has used it up can't keep us writing to a login that is disconnected.
    let google = login(id, "google").await;
    ann.post(&format!("/account/logins/{google}/remove"), &[]).await;
    assert_eq!(ann.who().await.as_deref(), Some(WORK.email));

    app.travel((24 * 3600 - 1).seconds());
    ann.go("github", "sign-in", WORK).await;
    ann.post(NAME, &[("name", "One more")]).await.assert_status(429);
    app.travel(1.seconds());
    ann.post(NAME, &[("name", "One more")])
        .await
        .assert_redirect_to(DETAILS);
    assert_eq!(name().await, "One more");
}

/// Whoever is in the account does everything that the page shows, hundreds of times.
#[laravel::test(app = create)]
async fn a_change_is_never_pushed_out_of_sight(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    ann.connect("github", WORK).await;
    let lines = async |ann: &mut Browser<'_>| {
        let page = ann.get("/account/security").await;
        let text = page.text();
        let list = text
            .split("id=\"lately\"")
            .nth(1)
            .unwrap()
            .split("</ul>")
            .next()
            .unwrap();
        (page, list.matches("<li>").count())
    };
    let (page, before) = lines(&mut ann).await;
    assert_says(&page, "A passkey was added:");
    assert_says(&page, "GitHub was connected:");
    assert_eq!(before, 2);

    app.travel(1.hours());
    let by = By {
        person: person(ANN.email).await,
        ip: [127, 0, 0, 1].into(),
    };
    for _ in 0..150 {
        for action in [
            Action::ContactChanged,
            Action::DataDownloaded,
            Action::RecoveryCodesReplaced,
            Action::AppAdded,
            Action::AppRemoved,
            Action::TwoFactorOn,
            Action::TwoFactorOff,
            Action::PasskeyRemoved,
        ] {
            audit::record(by, action, None, None).await?;
        }
        for action in [Action::LoginConnected, Action::LoginRemoved] {
            audit::record(by, action, None, Some("google")).await?;
        }
    }
    let (page, after) = lines(&mut ann).await;
    // One line for each kind, and for each provider.
    assert_eq!(after, 12);
    assert_says(&page, "A passkey was added:");
    assert_says(&page, "GitHub was connected:");
    assert_says(&page, "The recovery codes were replaced, 150 times. Last time:");
    let shown = audit::changes(by.person).await?;
    assert_eq!(shown.iter().map(|change| change.times).sum::<i64>(), 1502);
    assert!(
        shown.is_sorted_by_key(|change| std::cmp::Reverse(change.last_at)),
        "{shown:?}"
    );
    assert_eq!(shown.last().map(|change| change.times), Some(1));
    Ok(())
}

#[laravel::test(app = create)]
async fn an_account_has_room_for_twenty_logins_and_passkeys(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    let id = person(ANN.email).await;
    let now = laravel::now().timestamp();
    for number in 2..MOST_LOGINS {
        db::table("identities")
            .insert(values! {
                id: uuid7(), person_id: id, provider: "google", provider_user_id: format!("more-{number}"),
                email: None::<String>, email_verified: false, connected_at: now,
            })
            .await?;
    }
    // The last that fits, and then one too many.
    ann.connect("github", WORK).await;
    assert_says(&ann.get("/account/security").await, "GitHub is connected.");
    let another = Someone { id: 6, ..WORK };
    ann.connect("github", another)
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "at most 20 logins");
    // Nor by way of an empty account.
    Browser::new(&app).sign_up("google", BO).await;
    ann.connect("google", BO).await.assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "at most 20 logins");
    assert_eq!(
        (people::logins(id).await?.len(), count("people").await),
        (MOST_LOGINS, 2)
    );
    // One that is there already isn't one more.
    ann.connect("github", WORK).await;
    assert_says(&ann.get("/account/security").await, "already connected");

    // Those below are made up, and can't be read when a new one is asked for. So that comes first.
    let options = ann.ask_for_new().await;
    let reply = Device::new().make(&options);
    for number in 1..passkeys::MOST {
        db::table("passkeys")
            .insert(values! {
                id: uuid7(), person_id: id, credential_hash: format!("more-{number}"), credential: "{}",
                counter: 0_i64, name: "One more", added_at: now,
            })
            .await?;
    }
    ann.keep_passkey(&reply, "Too many")
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "at most 20 passkeys");
    assert_eq!(count("passkeys").await, passkeys::MOST);
    Ok(())
}

// The pages.

#[laravel::test(app = create)]
async fn the_pages_load_only_our_own_script_and_are_never_kept(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    ann.save_codes(RECOVERY).await;
    let mut pages = Vec::new();
    for path in [DETAILS, DATA, DELETE] {
        pages.push(ann.get(path).await);
    }
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    for path in ["/account", DELETE] {
        pages.push(ann.get(path).await);
    }
    for page in &pages {
        page.assert_ok()
            .assert_header("cache-control", "no-store")
            .assert_header("x-frame-options", "DENY");
        let html = page.text();
        assert_eq!(html.matches("<script").count(), 2, "{html}");
        assert_eq!(html.matches("<script type=\"module\" src=\"/frame.js?v=").count(), 1);
        for never in ["style=", "src=\"http", "href=\"http", "onclick", "data:"] {
            assert!(!html.contains(never), "{never} in {html}");
        }
    }
}
