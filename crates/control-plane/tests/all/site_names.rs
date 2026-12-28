//! Reserving names for future sites, and trying to get around the rules in record 0003, Decisions 13, 21 to 26, 28,
//! 30, 31, 41, 44 and 52.

use crate::support::authenticator::Device;
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::people::{self, Asker};
use app::site_names::rules::Name;
use app::site_names::{self, Changed, Reserved};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

const NAMES: &str = "/account/names";
const NEW: &str = "/account/names/new";
const CHECK: &str = "/account/names/check";

/// The exact words in Decision 28, as a page has them.
const NOT_HOSTING_YET: &str = "<b>This reserves a name. It isn’t hosting yet.</b> Your site can’t be opened until \
     hosting is ready. Hosting will be a paid service. You pay nothing now, we don’t ask for a card, and you’re not \
     committing to buy anything.";

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

async fn rows() -> u64 {
    db::table("site_names").count().await.unwrap()
}

#[derive(Debug, PartialEq, Eq, db::FromRow)]
struct Row {
    id: Uuid,
    account_id: Option<Uuid>,
    reserved_at: Timestamp,
    released_at: Option<Timestamp>,
}

async fn row(name: &str) -> Option<Row> {
    db::table("site_names")
        .select(["id", "account_id", "reserved_at", "released_at"])
        .filter(col("name").eq(name))
        .first()
        .await
        .unwrap()
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

impl Browser<'_> {
    async fn reserve(&mut self, name: &str) -> TestResponse {
        self.post(NAMES, &[("name", name)]).await
    }

    /// Reserve a name that is free. Gives the address of its page.
    async fn gets(&mut self, name: &str) -> String {
        let answer = self.reserve(name).await;
        let page = format!("{NAMES}/{}", row(name).await.expect("it's reserved").id);
        answer.assert_redirect_to(&page);
        page
    }

    async fn check(&mut self, name: &str) -> TestResponse {
        self.post(CHECK, &[("name", name)]).await
    }
}

async fn asker(someone: Someone) -> Asker {
    let person = people::find(id_of(someone.email).await).await.unwrap().unwrap();
    Asker {
        by: By {
            person: person.id,
            ip: [127, 0, 0, 1].into(),
        },
        round: person.session_round,
    }
}

async fn account_of(someone: Someone) -> Uuid {
    let account = people::personal_account_id(id_of(someone.email).await).await;
    account.unwrap().unwrap()
}

fn name(name: &str) -> Name {
    Name::parse(name).unwrap()
}

// From choosing a name to having it.

#[laravel::test(app = create)]
async fn someone_reserves_a_name_releases_it_and_takes_it_back(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let account = ann.get("/account").await;
    assert_says(&account, "href=\"/account/names/new\">Reserve a site name</a>");
    let choose = ann.get(NEW).await;
    choose.assert_ok().assert_header("cache-control", "no-store");
    assert_says(&choose, NOT_HOSTING_YET);
    assert_says(&choose, "Names are for sites you plan to build.");

    // Capitals and spaces around it are put right, and nothing else is.
    ann.reserve(" Bakery ").await;
    let reserved = row("bakery").await.unwrap();
    assert_eq!(reserved.account_id, Some(account_of(ANN).await));
    assert_eq!((reserved.reserved_at, reserved.released_at), (now(), None));
    let page = format!("{NAMES}/{}", reserved.id);
    let shown = ann.get(&page).await;
    for says in [
        "Your name is reserved",
        "<b>bakery</b>",
        "<dt>Held by</dt><dd>Ann</dd>",
        NOT_HOSTING_YET,
        "It lasts until 90 days after hosting opens, and there’s no date for that.",
        "bakery.componentor.app",
    ] {
        assert_says(&shown, says);
    }
    assert_says(
        &ann.get("/account/names").await,
        &format!("<a href=\"{page}\"><b>bakery</b></a>"),
    );
    // Pressing the button twice is no mistake to talk about.
    let again = ann.reserve("bakery").await;
    again.assert_ok();
    assert_says(&again, "You have bakery already.");

    app.travel(5.minutes());
    let about = ann.get(&format!("{page}/release")).await;
    assert_says(&about, "For 7 days, nobody else can reserve it");
    ann.post(&format!("{page}/release"), &[])
        .await
        .assert_redirect_to(&page);
    assert_eq!(row("bakery").await.unwrap().released_at, Some(now()));
    let shown = ann.get(&page).await;
    assert_says(&shown, "This name is released");
    shown.assert_dont_see(NOT_HOSTING_YET);
    assert_says(&ann.get("/account").await, "A site name was released");
    assert_says(
        &ann.reserve("bakery").await,
        "You released bakery, and can still take it back.",
    );

    app.travel(3.days());
    ann.sign_in("google", ANN).await;
    ann.post(&format!("{page}/take-back"), &[])
        .await
        .assert_redirect_to(&page);
    // As if nothing had happened: the time of the reservation is the old one.
    assert_eq!(row("bakery").await, Some(reserved));
    assert_says(&ann.get(&page).await, "Your name is reserved");
    for action in ["site_name_reserved", "site_name_released", "site_name_taken_back"] {
        assert_eq!(logged(action).await, 1, "{action}");
    }
    // The log says which reservation it was, but not the name.
    let log = componentor_migrations::testing::rows(&db::default_connection()?).await;
    assert!(!format!("{:?}", log["audit_log"]).contains("bakery"));
    Ok(())
}

#[laravel::test(app = create)]
async fn what_cannot_be_a_name_gets_a_reason_and_an_idea(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    for (typed, reason, idea) in [
        ("kafé", "the letters a to z, digits and hyphens", Some("kafe")),
        ("my--shop", "there can’t be two in a row", Some("my-shop")),
        ("ab", "at least 3 characters", Some("my-ab")),
        ("2026", "at least one letter", Some("my-2026")),
        ("", "Please write a name.", None),
        ("adm1n", "Nobody can have that name.", None),
        ("paypal", "write to post@siglar.no, and a person will look at it", None),
    ] {
        for answer in [ann.reserve(typed).await, ann.check(typed).await] {
            answer.assert_ok();
            assert_says(&answer, reason);
            match idea {
                Some(idea) => assert_says(&answer, &format!("name=\"name\" value=\"{idea}\"")),
                None => {
                    answer.assert_dont_see("free:");
                }
            }
        }
        assert_eq!(rows().await, 0, "{typed}");
    }
    // What they typed is still in the field.
    assert_says(&ann.reserve("kafé").await, "value=\"kafé\"");
    // A form without the field, and one that is far too long.
    ann.post(NAMES, &[]).await.assert_ok();
    ann.reserve(&"x".repeat(50_000)).await.assert_ok();
    assert_eq!(rows().await, 0);
}

#[laravel::test(app = create)]
async fn a_script_in_a_name_stays_text(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    for typed in [
        "<script>alert(1)</script>",
        "\"><img src=x onerror=alert(1)>",
        "' onfocus='alert(1)",
    ] {
        for answer in [ann.reserve(typed).await, ann.check(typed).await] {
            answer.assert_ok();
            let text = answer.text();
            for never in ["<script>", "<img", "' onfocus"] {
                assert!(!text.contains(never), "{never} in {text}");
            }
        }
    }
    // The idea for it is a name like any other.
    assert_says(&ann.check("<script>").await, "value=\"script\"");
}

#[laravel::test(app = create)]
async fn a_taken_name_gets_only_ideas_that_are_free(app: Application) {
    let _http = honest();
    let mut bo = sign_up(&app, BO).await;
    for taken in ["bakery", "my-bakery", "kafe"] {
        bo.gets(taken).await;
    }
    let released = bo.gets("bakery-online").await;
    bo.post(&format!("{released}/release"), &[]).await;
    let mut ann = sign_up(&app, ANN).await;
    for answer in [ann.reserve("bakery").await, ann.check("bakery").await] {
        assert_says(&answer, "bakery is taken.");
        for free in ["the-bakery", "bakery-home", "bakery-2"] {
            assert_says(&answer, &format!("value=\"{free}\""));
        }
        for never in ["\"my-bakery\"", "\"bakery-online\"", "\"bakery-3\""] {
            answer.assert_dont_see(never);
        }
        // Nor whose it is.
        for hers in ["Held by", BO.email] {
            answer.assert_dont_see(hers);
        }
    }
    // What was meant can be taken too.
    let answer = ann.check("kafé").await;
    answer.assert_dont_see("\"kafe\"");
    assert_says(&answer, "value=\"my-kafe\"");
    // To her, a name that Bo released is taken, for as long as he can take it back.
    assert_says(&ann.reserve("bakery-online").await, "bakery-online is taken.");
    assert_says(&ann.check("free-name").await, "free-name is free.");
    // Between customers only the exact name counts.
    ann.gets("mybakery").await;
}

// Times.

#[laravel::test(app = create)]
async fn a_released_name_is_kept_for_exactly_7_days(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.gets("bakery").await;
    let id = row("bakery").await.unwrap().id;
    ann.post(&format!("{page}/release"), &[]).await;
    // Releasing it again doesn't move the day.
    let released_at = row("bakery").await.unwrap().released_at;
    app.travel(1.minutes());
    ann.post(&format!("{page}/release"), &[])
        .await
        .assert_redirect_to(&page);
    assert_eq!(row("bakery").await.unwrap().released_at, released_at);
    assert_eq!(logged("site_name_released").await, 1);

    app.travel((7 * 24 * 3600 - 60 - 1).seconds());
    let mut bo = sign_up(&app, BO).await;
    site_names::clean_up().await?;
    assert_says(&bo.reserve("bakery").await, "bakery is taken.");
    assert_eq!(site_names::take_back(asker(ANN).await, id).await?, Changed::Done);
    assert_eq!(site_names::release(asker(ANN).await, id).await?, Changed::Done);

    // Free for everyone from this second on, although the row still waits for the clean-up.
    app.travel((7 * 24 * 3600).seconds());
    ann.sign_in("google", ANN).await;
    assert_eq!(rows().await, 1);
    ann.post(&format!("{page}/take-back"), &[]).await.assert_status(404);
    ann.get(&page).await.assert_status(404);
    ann.get("/account").await.assert_dont_see("bakery");
    bo.sign_in("google", BO).await;
    assert_says(&bo.check("bakery").await, "bakery is free.");
    bo.gets("bakery").await;
    let his = row("bakery").await.unwrap();
    assert_eq!((rows().await, his.account_id), (1, Some(account_of(BO).await)));
    assert_ne!(his.id, id);
    ann.post(&format!("{page}/take-back"), &[]).await.assert_status(404);
    assert_eq!(row("bakery").await, Some(his));

    // The clean-up takes only what is over.
    for name in ["one", "two", "three"] {
        bo.gets(name).await;
    }
    for name in ["one", "two"] {
        let one = row(name).await.unwrap().id;
        assert_eq!(site_names::release(asker(BO).await, one).await?, Changed::Done);
        app.travel(1.days());
    }
    app.travel(5.days());
    site_names::clean_up().await?;
    let left: Vec<String> = db::table("site_names").order_by(col("name")).pluck("name").await?;
    assert_eq!(left, ["bakery", "three", "two"].map(str::to_owned));
    // Nothing runs out by itself, however long it takes.
    app.travel(400.days());
    site_names::clean_up().await?;
    assert_eq!(rows().await, 2);
    Ok(())
}

// Who may.

#[laravel::test(app = create)]
async fn only_an_owner_or_an_admin_changes_the_names_of_an_account(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    sign_up(&app, BO).await;
    let organization = uuid7();
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "Bakers", created_at: now() })
        .await?;
    let (ann_id, bo_id) = (id_of(ANN.email).await, id_of(BO.email).await);
    for (person, role) in [(ann_id, "owner"), (bo_id, "owner")] {
        db::table("memberships")
            .insert(values! { account_id: organization, person_id: person, role: role, created_at: now() })
            .await?;
    }
    let become_ = async |role: &str| {
        let hers = col("person_id").eq(ann_id) & col("account_id").eq(organization);
        let hers = db::table("memberships").filter(hers);
        hers.update(values! { role: role }).await.unwrap();
    };
    let done = site_names::reserve(asker(BO).await, organization, &name("bakers")).await?;
    assert!(matches!(done, Reserved::Done(_)));
    let id = row("bakers").await.unwrap().id;
    let page = format!("{NAMES}/{id}");

    for role in ["member", "billing", "a-role-from-later", ""] {
        become_(role).await;
        let refused = site_names::reserve(asker(ANN).await, organization, &name("bread")).await?;
        assert!(matches!(refused, Reserved::NotAllowed), "{role}: {refused:?}");
        // Every role sees the names, without the buttons.
        let shown = ann.get(&page).await;
        assert_says(&shown, "<dt>Held by</dt><dd>Bakers</dd>");
        shown.assert_dont_see("/release");
        for path in ["/account", "/account/names"] {
            ann.get(path).await.assert_see("bakers").assert_dont_see("/release");
        }
        ann.get(&format!("{page}/release")).await.assert_redirect_to(&page);
        ann.post(&format!("{page}/release"), &[])
            .await
            .assert_redirect_to(&page);
        assert_says(&ann.get(&page).await, "Only an owner or an admin");
        assert_eq!(row("bakers").await.unwrap().released_at, None, "{role}");

        site_names::release(asker(BO).await, id).await?;
        ann.get(&page).await.assert_dont_see("take-back");
        ann.post(&format!("{page}/take-back"), &[])
            .await
            .assert_redirect_to(&page);
        assert!(row("bakers").await.unwrap().released_at.is_some(), "{role}");
        site_names::take_back(asker(BO).await, id).await?;
        db::table("rate_limits").delete().await?;
    }
    assert_eq!(rows().await, 1);

    for role in ["admin", "owner"] {
        become_(role).await;
        assert_says(&ann.get(&page).await, &format!("{page}/release"));
        ann.post(&format!("{page}/release"), &[]).await;
        assert!(row("bakers").await.unwrap().released_at.is_some(), "{role}");
        ann.post(&format!("{page}/take-back"), &[]).await;
        assert_eq!(row("bakers").await.unwrap().released_at, None, "{role}");
    }
    // Her own account is another one, and what the organization has is hers to go to, not taken.
    assert_says(&ann.reserve("bakers").await, "You have bakers already.");

    // Out of the organization, the name is like one that doesn't exist.
    db::table("memberships")
        .filter(col("person_id").eq(ann_id) & col("account_id").eq(organization))
        .delete()
        .await?;
    ann.get(&page).await.assert_status(404);
    let refused = site_names::reserve(asker(ANN).await, organization, &name("bread")).await?;
    assert!(matches!(refused, Reserved::NotAllowed));
    Ok(())
}

#[laravel::test(app = create)]
async fn somebody_elses_name_is_like_one_that_does_not_exist(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut bo = sign_up(&app, BO).await;
    let his = [bo.gets("bakery").await, bo.gets("released").await];
    bo.post(&format!("{}/release", his[1]), &[]).await;
    let before = (row("bakery").await, row("released").await);
    let mut ann = sign_up(&app, ANN).await;
    let missing = format!("{NAMES}/{}", uuid7());
    for page in &his {
        for (method, end) in [
            ("GET", ""),
            ("GET", "/release"),
            ("POST", "/release"),
            ("POST", "/take-back"),
        ] {
            let form = [("account", account_of(BO).await.to_string())];
            let form = form.each_ref().map(|(name, value)| (*name, value.as_str()));
            let answer = ann.with(method, &format!("{page}{end}"), &form).await;
            let nothing = ann.with(method, &format!("{missing}{end}"), &form).await;
            answer.assert_status(404);
            assert_eq!(answer.text(), nothing.text(), "{method} {end}");
        }
    }
    // Nor can a form reserve one for his account.
    let account = account_of(BO).await.to_string();
    for field in ["account", "account_id"] {
        ann.post(NAMES, &[("name", "for-bo"), (field, &account)]).await;
    }
    assert_eq!(row("for-bo").await.unwrap().account_id, Some(account_of(ANN).await));
    ann.get(&format!("{NAMES}?after={}", row("bakery").await.unwrap().id))
        .await
        .assert_dont_see("bakery")
        .assert_see("for-bo");
    assert_eq!((row("bakery").await, row("released").await), before);

    // Someone who isn't signed in only gets to the sign-in page.
    let mut nobody = Browser::new(&app);
    for path in [NAMES, NEW, &his[0]] {
        nobody.get(path).await.assert_redirect_to("/sign-in");
    }
    for path in [NAMES, CHECK] {
        let answer = nobody.post(path, &[("name", "bakery")]).await;
        answer.assert_redirect_to("/sign-in");
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn a_request_from_another_site_changes_nothing(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let (one, two) = (ann.gets("bakery").await, ann.gets("released").await);
    ann.post(&format!("{two}/release"), &[]).await;
    let before = (row("bakery").await, row("released").await);
    for path in [NAMES, CHECK, &format!("{one}/release"), &format!("{two}/take-back")] {
        for site in ["cross-site", "same-site"] {
            let forged = app
                .post(path)
                .form([("name", "forged")])
                .header("cookie", ann.cookie.as_deref().unwrap())
                .header("sec-fetch-site", site)
                .header("origin", "https://example.com")
                .await;
            forged.assert_forbidden();
        }
    }
    assert_eq!((row("bakery").await, row("released").await), before);
    assert_eq!(row("forged").await, None);
}

/// Decision 44: a stolen login must not be enough for long to give a name away.
#[laravel::test(app = create)]
async fn releasing_takes_a_fresh_check_and_the_rest_does_not(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.gets("bakery").await;
    let release = format!("{page}/release");
    let confirm = format!("/account/confirm?next={release}");
    app.travel(11.minutes());
    ann.get(&release).await.assert_redirect_to(&confirm);
    ann.post(&release, &[]).await.assert_redirect_to(&confirm);
    assert_eq!(row("bakery").await.unwrap().released_at, None);
    // After it, they are back where they were.
    let trip = ann.leave_for("google", &[("for", "confirm"), ("next", &release)]).await;
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to(&release);
    ann.post(&release, &[]).await.assert_redirect_to(&page);
    assert!(row("bakery").await.unwrap().released_at.is_some());

    app.travel(11.minutes());
    ann.post(&format!("{page}/take-back"), &[])
        .await
        .assert_redirect_to(&page);
    assert_eq!(row("bakery").await.unwrap().released_at, None);
    ann.gets("another").await;

    // For someone with a passkey, a login isn't enough.
    let mut key = Device::new();
    ann.sign_in("google", ANN).await;
    ann.add_passkey(&mut key, "Key").await;
    app.travel(11.minutes());
    ann.sign_in("google", ANN).await;
    ann.post(&release, &[]).await.assert_redirect_to(&confirm);
    assert_eq!(row("bakery").await.unwrap().released_at, None);
}

// Limits.

#[laravel::test(app = create)]
async fn ten_changes_an_hour_and_only_changes_count(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut bo = sign_up(&app, BO).await;
    bo.gets("bakery").await;
    let mut ann = sign_up(&app, ANN).await;
    // None of these is a change.
    for _ in 0..4 {
        for typed in ["bakery", "kafé", "admin"] {
            ann.reserve(typed).await.assert_ok();
        }
    }
    let page = ann.gets("name-0").await;
    for number in 1..8 {
        ann.gets(&format!("name-{number}")).await;
    }
    ann.post(&format!("{page}/release"), &[])
        .await
        .assert_redirect_to(&page);
    ann.post(&format!("{page}/take-back"), &[])
        .await
        .assert_redirect_to(&page);
    let limited = ann.reserve("name-8").await;
    limited.assert_status(429);
    assert_says(&limited, "Please wait 60 minutes");
    ann.post(&format!("{page}/release"), &[]).await.assert_status(429);
    assert_eq!(
        (row("name-8").await, row("name-0").await.unwrap().released_at),
        (None, None)
    );
    // It's for each person.
    bo.gets("name-8").await;
    app.travel((3600 - 1).seconds());
    ann.reserve("name-9").await.assert_status(429);
    app.travel(1.seconds());
    ann.gets("name-9").await;
    Ok(())
}

#[laravel::test(app = create)]
async fn thirty_checks_a_minute_and_reserving_still_works_after_them(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut bo = sign_up(&app, BO).await;
    bo.gets("bakery").await;
    let mut ann = sign_up(&app, ANN).await;
    for number in 0..30 {
        // A refused name gets ideas that are free, so it counts too.
        let typed = if number % 2 == 0 { "bakery" } else { "kafé" };
        ann.check(typed).await.assert_ok();
    }
    let limited = ann.check("bakery").await;
    limited.assert_status(429);
    assert_eq!(limited.header("retry-after"), Some("60"));
    ann.reserve("kafé").await.assert_status(429);
    bo.check("bakery").await.assert_ok();

    // Someone who types fast can still press the button. What fails then counts as a change, or it would be a way to
    // check more names.
    ann.gets("mine").await;
    for _ in 0..9 {
        assert_says(&ann.reserve("bakery").await, "bakery is taken.");
    }
    ann.reserve("bakery").await.assert_status(429);
    app.travel(60.seconds());
    ann.check("bakery").await.assert_ok();
}

// What the rest of the account knows about names.

#[laravel::test(app = create)]
async fn deleting_an_account_releases_its_names_for_good(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.gets("bakery").await;
    let early = ann.gets("early").await;
    ann.post(&format!("{early}/release"), &[]).await;
    let mut bo = sign_up(&app, BO).await;
    bo.gets("his").await;
    assert_says(&ann.get("/account/delete").await, "your site names are released");
    let his = row("his").await;
    // While it waits, the names are hers.
    ann.post("/account/delete", &[]).await.assert_redirect_to("/account");
    app.travel(3.days());
    let early_since = row("early").await.unwrap().released_at;
    assert_eq!(row("bakery").await.unwrap().released_at, None);
    app.travel(4.days());
    app::leaving::delete_due().await?;

    let freed = row("bakery").await.unwrap();
    assert_eq!((freed.account_id, freed.released_at), (None, Some(now())));
    // One that she had released before doesn't have to wait longer.
    let before = row("early").await.unwrap();
    assert_eq!((before.account_id, before.released_at), (None, early_since));
    assert_eq!(row("his").await, his);
    bo.sign_in("google", BO).await;
    assert_says(&bo.check("early").await, "early is free.");

    // Whoever comes back with the same login has no right to it.
    let mut again = sign_up(&app, ANN).await;
    again.post(&format!("{page}/take-back"), &[]).await.assert_status(404);
    again.get(&page).await.assert_status(404);
    assert_says(&again.reserve("bakery").await, "bakery is taken.");
    app.travel(7.days());
    bo.sign_in("google", BO).await;
    bo.gets("bakery").await;
    Ok(())
}

#[laravel::test(app = create)]
async fn an_account_with_a_name_is_never_empty(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut bo = Browser::new(&app);
    bo.sign_up("github", BO).await;
    let id = id_of(BO.email).await;
    assert!(people::is_empty(id).await?);
    let page = bo.gets("bakery").await;
    let mut ann = sign_up(&app, ANN).await;
    ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[("delete_empty", "true")]).await;
    assert!(people::find(id).await?.is_some());
    assert_eq!(row("bakery").await.unwrap().released_at, None);

    // Also while it can be taken back, and not after that.
    bo.post(&format!("{page}/release"), &[]).await;
    app.travel((7 * 24 * 3600 - 1).seconds());
    assert!(!people::is_empty(id).await?);
    app.travel(1.seconds());
    assert!(people::is_empty(id).await?);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_block_leaves_the_names_as_they_are(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.gets("bakery").await;
    let released = ann.gets("released").await;
    ann.post(&format!("{released}/release"), &[]).await;
    let before = (row("bakery").await, row("released").await);
    let old = asker(ANN).await;
    let mut cy = staff(&app, CY).await;
    let id = id_of(ANN.email).await;
    cy.block(id).await;

    // Staff see them, without anything to press.
    let details = cy.get(&format!("/staff/people/{id}")).await;
    for says in ["bakery", "released", "Released, and free for others from"] {
        assert_says(&details, says);
    }
    details.assert_dont_see("take-back").assert_dont_see("/release");

    // Neither a request that was under way, nor a new sign-in.
    assert!(matches!(
        site_names::reserve(old, account_of(ANN).await, &name("late")).await?,
        Reserved::Nobody
    ));
    let bakery = before.0.as_ref().unwrap().id;
    assert_eq!(site_names::release(old, bakery).await?, Changed::Nobody);
    ann.go("google", "sign-in", ANN).await;
    for (path, form) in [
        (NAMES, &[("name", "late")][..]),
        (CHECK, &[("name", "late")]),
        (&format!("{page}/release"), &[]),
        (&format!("{released}/take-back"), &[]),
    ] {
        ann.post(path, form).await.assert_redirect_to("/account/blocked");
    }
    for path in [NAMES, NEW, &page] {
        ann.get(path).await.assert_redirect_to("/account/blocked");
    }
    assert_eq!((row("bakery").await, row("released").await), before);
    assert_eq!(rows().await, 2);
    let mut bo = sign_up(&app, BO).await;
    assert_says(&bo.reserve("bakery").await, "bakery is taken.");
    // The copy of her data still has them.
    let file: Value = serde_json::from_str(&ann.post("/account/data", &[]).await.text())?;
    assert_eq!(file["site_names"].as_array().unwrap().len(), 2);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_download_has_the_names(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let mut bo = sign_up(&app, BO).await;
    bo.gets("his").await;
    ann.gets("bakery").await;
    let released = ann.gets("a-released-one").await;
    ann.post(&format!("{released}/release"), &[]).await;
    let text = ann.post("/account/data", &[]).await.text();
    let data: Value = serde_json::from_str(&text)?;
    let names = data["site_names"].as_array().unwrap();
    assert_eq!(names.len(), 2);
    assert_eq!(
        (&names[0]["name"], &names[1]["name"]),
        (&"a-released-one".into(), &"bakery".into())
    );
    assert!(names[0]["released_at"].is_string() && names[1]["released_at"].is_null());
    assert_eq!(names[1]["account_id"], data["accounts"][0]["id"]);
    Ok(())
}

#[laravel::test(app = create)]
async fn someone_with_many_names_finds_all_of_them(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.get(NAMES).await.assert_see("You have no names yet");
    let account = account_of(ANN).await;
    for number in 0..250 {
        db::table("site_names")
            .insert(values! {
                id: uuid7(), name: format!("shop-{number:03}"), account_id: account, reserved_at: now(),
            })
            .await?;
    }
    let front = ann.get("/account").await.text();
    assert_eq!(front.matches("<span>shop-").count(), 5);
    assert!(front.contains("See all 250<span class=\"hide\"> site names</span>"));

    let mut found = Vec::new();
    let mut next = NAMES.to_owned();
    for _ in 0..3 {
        let page = ann.get(&next).await.assert_ok().text();
        found.extend(
            page.split("<b>")
                .skip(1)
                .map(|rest| rest.split('<').next().unwrap().to_owned()),
        );
        if let Some(after) = page.split("?after=").nth(1) {
            next = format!("{NAMES}?after={}", after.split('"').next().unwrap());
        }
    }
    let all: Vec<String> = (0..250).map(|number| format!("shop-{number:03}")).collect();
    assert_eq!(found, all);

    let id = id_of(ANN.email).await;
    let details = staff(&app, CY).await.get(&format!("/staff/people/{id}")).await;
    assert_says(&details, "These are the newest 100 of 250.");
    Ok(())
}

#[laravel::test(app = create)]
async fn the_page_has_one_more_script_and_it_is_ours(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let html = ann.get(NEW).await.text();
    assert_eq!(html.matches("<script").count(), 3, "{html}");
    assert!(html.contains("src=\"/frame.js?v="));
    assert!(html.contains("<script src=\"/names.js?v="));
    for never in ["style=", "src=\"http", "href=\"http", "onclick"] {
        assert!(!html.contains(never), "{never} in {html}");
    }
    app.get("/names.js")
        .await
        .assert_ok()
        .assert_header("content-type", "text/javascript; charset=utf-8");
}

/// As on the live site.
#[laravel::test(app = app::testing::create)]
async fn without_a_way_to_sign_in_there_are_no_names(app: Application) {
    for path in [NAMES, NEW, "/names.js"] {
        app.get(path).await.assert_status(404);
    }
    app.get("/").await.assert_dont_see("site name");
}
