//! Apple with two copies of the app at the same moment (record 0001, Decision 76). These tests commit what they write, so
//! the requests really do meet in the database.

use crate::support::apple::{notice, tell};
use crate::support::copies::with_two_copies;
use crate::support::providers::{ANN, Browser, Someone, honest, revoked};
use crate::support::stand_in::{SETTINGS, apple_keys};
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::Uuid;

const ROUNDS: u8 = 12;

fn with_apple(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS).with_envs(apple_keys::settings())
}

/// Each round is about somebody else, at an address of their own.
fn browser(app: &Application, round: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, round, 1].into();
    browser
}

const fn someone(round: u8) -> Someone {
    Someone {
        id: 100 + round as u64,
        ..ANN
    }
}

async fn count(app: &Application, table: &str) -> u64 {
    app.scope(async || db::table(table).count().await).await.unwrap()
}

async fn log(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

async fn forget_people(app: &Application) {
    app.scope(async || {
        for table in [
            "people",
            "identities",
            "accounts",
            "memberships",
            "sessions",
            "audit_log",
            "apple_notices",
        ] {
            db::table(table).delete().await.unwrap();
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn apple_can_post_to_one_copy_and_the_browser_come_back_to_another() -> laravel::Result<()> {
    with_two_copies(with_apple, async |one, two| {
        let _http = two.scope(async || honest()).await;
        let mut there = Browser::new(one);
        let trip = there.leave("apple", "sign-in").await;
        there.post_back(&two.scope(async || trip.answer(ANN)).await).await;
        let mut here = there.through(two);
        here.get("/auth/apple/return")
            .await
            .assert_redirect_to("/sign-in/new-login");
        here.create().await.assert_redirect_to("/account");
        assert_eq!(here.through(one).who().await.as_deref(), Some(ANN.email));
    })
    .await
}

/// The same browser comes back twice. Only one of both gets what Apple sent, and the code goes to Apple once.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_is_used_once_at_the_same_moment_too() -> laravel::Result<()> {
    with_two_copies(with_apple, async |one, two| {
        let http = [one.scope(async || honest()).await, two.scope(async || honest()).await];
        for round in 0..ROUNDS {
            let mut a = browser(one, round);
            let trip = a.leave("apple", "sign-in").await;
            let answer = one.scope(async || trip.answer(someone(round))).await;
            let mut b = a.through(two);
            // Both posts at once too: the first one stays.
            tokio::join!(a.post_back(&answer), b.post_back(&answer));
            tokio::join!(a.get("/auth/apple/return"), b.get("/auth/apple/return"));
            let used: usize = http.iter().map(|http| http.sent().len()).sum();
            assert_eq!(used, usize::from(round) + 1);
            assert_eq!(count(one, "pending_sign_ins").await, 0);
        }
    })
    .await
}

/// Apple sends the same notice again before the first is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_notice_that_comes_twice_at_once_counts_once() -> laravel::Result<()> {
    with_two_copies(with_apple, async |one, two| {
        let _http = [one.scope(async || honest()).await, two.scope(async || honest()).await];
        for round in 0..ROUNDS {
            let who = someone(round);
            browser(one, round).sign_up("apple", who).await;
            for what in ["email-disabled", "account-deleted"] {
                let claims = one.scope(async || notice(what, &format!("{what} {round}"), who)).await;
                let (first, second) = tokio::join!(tell(one, &claims), tell(two, &claims));
                assert_eq!((first, second), (200, 200));
            }
            assert_eq!((log(one, "login_gone").await, log(one, "no_way_in").await), (1, 1));
            assert_eq!(
                (count(one, "identities").await, count(one, "apple_notices").await),
                (0, 2)
            );
            forget_people(one).await;
        }
    })
    .await
}

/// Ann disconnects Apple while Apple says that her account there is gone. It goes once, whoever comes first.
#[tokio::test(flavor = "multi_thread")]
async fn a_login_goes_once_when_both_want_it_gone() -> laravel::Result<()> {
    with_two_copies(with_apple, async |one, two| {
        let http = [one.scope(async || honest()).await, two.scope(async || honest()).await];
        for round in 0..ROUNDS {
            let who = someone(round);
            let mut ann = browser(one, round);
            ann.sign_up("google", ANN).await;
            ann.connect("apple", who).await;
            let id: Uuid = one
                .scope(async || {
                    let then = laravel::now().timestamp() - std::time::Duration::from_hours(30 * 24);
                    db::table("identities")
                        .update(values! { connected_at: then })
                        .await
                        .unwrap();
                    let apple = db::table("identities").filter(col("provider").eq("apple"));
                    apple.value("id").await.unwrap().unwrap()
                })
                .await;
            let trip = ann
                .leave_for("apple", &[("for", "disconnect"), ("login", &id.to_string())])
                .await;
            let answer = one.scope(async || trip.answer(who)).await;
            ann.post_back(&answer).await;
            let claims = two
                .scope(async || notice("account-deleted", &format!("gone {round}"), who))
                .await;
            let before = revoked(&http[0]).len();
            let (_, told) = tokio::join!(ann.get("/auth/apple/return"), tell(two, &claims));
            assert_eq!(told, 200);
            let (by_ann, by_apple) = (log(one, "login_removed").await, log(one, "login_gone").await);
            assert_eq!((by_ann + by_apple, count(one, "identities").await), (1, 1));
            assert_eq!(u64::try_from(revoked(&http[0]).len() - before).unwrap(), by_ann);
            assert_eq!(log(one, "no_way_in").await, 0);
            assert!(ann.who().await.is_some());
            forget_people(one).await;
        }
    })
    .await
}
