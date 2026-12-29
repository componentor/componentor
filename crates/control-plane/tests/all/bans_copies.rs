//! Blocking someone while something else happens to them, through two copies of the app (record 0001, Decision 76).

use crate::support::authenticator::Device;
use crate::support::copies::{delete_account, with_a_key_each, with_two_copies};
use crate::support::providers::{ANN, Browser, Someone, honest};
use crate::support::staff::{CY, DI, id_of, protected_long_ago, staff};
use crate::support::stand_in::SETTINGS;
use app::bans;
use app::leaving;
use componentor_accounts::keyed_hash;
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::Uuid;
use laravel::testing::MakesConsoleRequests;

const ROUNDS: u8 = 12;

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

async fn count(app: &Application, table: &str) -> u64 {
    app.scope(async || db::table(table).count().await).await.unwrap()
}

async fn logged(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

/// The last entry in the log about this.
async fn last(action: &str) -> Option<Uuid> {
    let entries = db::table("audit_log").filter(col("action").eq(action));
    entries.order_by(col("id").desc()).value("id").await.unwrap()
}

async fn id(app: &Application, someone: Someone) -> Uuid {
    app.scope(async || id_of(someone.email).await).await
}

async fn block_of(app: &Application, person: Uuid) -> Option<Uuid> {
    let ban = app.scope(async || bans::of(person).await).await.unwrap();
    ban.map(|ban| ban.id)
}

/// Ann as she was before this round.
async fn start_over(app: &Application) {
    app.scope(async || {
        let ann: Vec<Uuid> = db::table("people")
            .filter(col("email").eq(ANN.email))
            .pluck("id")
            .await
            .unwrap();
        for ann in ann {
            delete_account(ann).await;
        }
        for table in ["bans", "blocked_logins"] {
            db::table(table).delete().await.unwrap();
        }
        let cy_and_di = db::table("people").pluck("id").await.unwrap();
        let others: Vec<Uuid> = cy_and_di;
        assert!(others.len() <= 2);
    })
    .await;
}

/// As if everyone who asked had done that 7 days ago.
async fn due(app: &Application, person: Uuid) {
    let update = async || {
        let past = laravel::now().timestamp() - std::time::Duration::from_secs(2);
        let them = db::table("people").filter(col("id").eq(person));
        them.update(values! { delete_at: past }).await
    };
    app.scope(update).await.unwrap();
}

fn at(app: &Application, round: u8, last: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, round, last].into();
    browser
}

/// The last ID from the same millisecond. Entries are made behind the same lock and their IDs begin with the time,
/// so one that was made before never comes after this.
fn end_of_the_moment(id: Uuid) -> Uuid {
    Uuid::from_u128(id.as_u128() | ((1 << 80) - 1))
}

/// Whatever she does at that moment happened before the block or not at all, and she is out afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_at_the_moment_of_the_block_never_comes_after_it() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        for round in 0..2 * ROUNDS {
            let mut ann = at(two, round, 1);
            ann.sign_up("google", ANN).await;
            let person = id(one, ANN).await;
            let trip = ann.leave("github", "connect").await;
            let answer = two.scope(async || trip.answer(Someone { id: 5, ..ANN })).await;
            let mut device = two.scope(async || Device::new()).await;
            let options = ann.ask_for_new().await;
            let mut new = at(two, round, 2);
            let entering = new.leave("google", "sign-in").await;
            let enters = two.scope(async || entering.answer(ANN)).await;

            let does = async {
                match round % 4 {
                    0 => {
                        ann.arrive("github", &answer).await;
                    }
                    1 => {
                        ann.keep_passkey(&device.make(&options), "Late").await;
                    }
                    2 => {
                        ann.post("/account/delete", &[]).await;
                    }
                    _ => {
                        new.arrive("google", &enters).await;
                    }
                }
            };
            let (blocked, ()) = tokio::join!(cy.block(person), does);
            blocked.assert_redirect_to(format!("/staff/people/{person}"));
            assert!(block_of(one, person).await.is_some(), "round {round}");

            // Nothing she held before opens anything, and what she got at that moment opens only the page about it.
            assert_eq!(ann.get("/account/blocked").await.header("location"), Some("/sign-in"));
            let page = new.get("/account").await;
            let to = page.header("location");
            assert!(
                matches!(to, Some("/account/blocked" | "/sign-in")),
                "{to:?} in round {round}"
            );

            let after: u64 = one
                .scope(async || {
                    let last = last("person_blocked").await.unwrap();
                    let hers = db::table("audit_log")
                        .filter(col("person_id").eq(person) & col("action").is_in(["login_connected", "passkey_added"]))
                        .filter(col("id").gt(end_of_the_moment(last)));
                    hers.count().await.unwrap()
                })
                .await;
            assert_eq!(after, 0, "a change after the block in round {round}");
            start_over(one).await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn two_members_of_staff_who_block_someone_together_do_it_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (mut cy, mut di) = (staff(one, CY).await, staff(two, DI).await);
        for round in 0..ROUNDS {
            at(one, round, 1).sign_up("google", ANN).await;
            let person = id(one, ANN).await;
            let before = logged(one, "person_blocked").await;
            let (first, second) = tokio::join!(cy.block(person), di.block(person));
            for answer in [first, second] {
                answer.assert_redirect_to(format!("/staff/people/{person}"));
            }
            assert_eq!(count(one, "bans").await, 1);
            assert_eq!(logged(one, "person_blocked").await, before + 1);

            // One says yes to the appeal and the other says no.
            let mut ann = at(one, round, 1);
            ann.go("google", "sign-in", ANN)
                .await
                .assert_redirect_to("/account/blocked");
            ann.appeal("It wasn’t me.").await;
            let block = block_of(one, person).await.unwrap();
            let decided = logged(one, "appeal_granted").await + logged(one, "appeal_rejected").await;
            tokio::join!(cy.lift(block), di.keep_blocked(block));
            assert_eq!(block_of(one, person).await, None);
            assert_eq!(
                logged(one, "appeal_granted").await + logged(one, "appeal_rejected").await,
                decided + 1,
                "round {round}"
            );
            assert!(ann.who().await.is_some());
            start_over(one).await;
        }
    })
    .await
}

/// The account goes, and at the same moment someone makes a new one with the same login, or connects it to
/// another account.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_login_never_slips_through_while_the_account_goes() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        for round in 0..3 * ROUNDS {
            let mut ann = at(one, round, 1);
            ann.sign_up("google", ANN).await;
            ann.connect("github", Someone { id: 5, ..ANN }).await;
            let person = id(one, ANN).await;
            cy.block(person).await;
            // This browser proved the login a moment before the account was made, as far as it knows.
            let mut new = at(two, round, 2);
            let mut other = at(two, round, 3);
            let back = Someone {
                id: 5,
                email: "back@example.com",
                ..ANN
            };
            let trips = (
                new.leave("github", "sign-in").await,
                other.leave("google", "sign-in").await,
            );
            let answers = two.scope(async || (trips.0.answer(back), trips.1.answer(ANN))).await;
            due(one, person).await;
            let (gone, ()) = tokio::join!(one.scope(async || leaving::delete_due().await), async {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round % 12) * 300)).await;
                tokio::join!(
                    async {
                        new.arrive("github", &answers.0).await;
                        new.create().await;
                    },
                    async {
                        other.arrive("google", &answers.1).await;
                        other.create().await;
                    }
                );
            });
            gone.unwrap();
            // Only Cy is left.
            assert_eq!(count(one, "people").await, 1, "round {round}");
            assert_eq!(count(one, "identities").await, 1, "round {round}");
            assert_eq!(count(one, "blocked_logins").await, 2);
            for browser in [&mut new, &mut other] {
                assert_eq!(browser.who().await, None);
            }
            start_over(one).await;
        }
    })
    .await
}

/// Being made staff and being blocked can't both happen.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_becomes_staff_at_the_moment_of_a_block() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        let (mut blocked, mut added) = (0, 0);
        for round in 0..ROUNDS {
            let mut ann = at(two, round, 1);
            ann.sign_up("google", ANN).await;
            let mut device = two.scope(async || Device::new()).await;
            ann.add_passkey(&mut device, "Key").await;
            let person = id(one, ANN).await;
            two.scope(async || protected_long_ago(person).await).await;
            let command = async { two.command(&format!("staff:add {person} --by Test")).await };
            tokio::join!(cy.block(person), command);
            let is_blocked = block_of(one, person).await.is_some();
            let is_staff = one
                .scope(async || app::staff::standing(person).await)
                .await
                .unwrap()
                .is_some();
            assert!(
                is_blocked != is_staff,
                "blocked {is_blocked}, staff {is_staff} in round {round}"
            );
            blocked += u8::from(is_blocked);
            added += u8::from(is_staff);
            start_over(one).await;
        }
        assert_eq!(blocked + added, ROUNDS);
    })
    .await
}

/// Someone is taken off the list while they act. Either they did it before, or they didn't.
#[tokio::test(flavor = "multi_thread")]
async fn staff_who_are_removed_do_nothing_afterwards() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        let me = id(one, CY).await;
        for round in 0..ROUNDS {
            at(one, round, 1).sign_up("google", ANN).await;
            let person = id(one, ANN).await;
            let command = async {
                two.command(&format!("staff:remove {me} --by Test"))
                    .await
                    .assert_successful();
            };
            tokio::join!(cy.block(person), command);
            let (blocked, removed) = one
                .scope(async || (last("person_blocked").await, last("staff_removed").await.unwrap()))
                .await;
            if block_of(one, person).await.is_some() {
                assert!(blocked.unwrap() < end_of_the_moment(removed), "round {round}");
            }
            assert_eq!(cy.get("/staff").await.status(), 404);
            two.command(&format!("staff:add {me} --by Test"))
                .await
                .assert_successful();
            start_over(one).await;
        }
    })
    .await
}

/// While a key is being replaced, each copy knows both.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_login_is_known_also_while_the_key_changes() -> laravel::Result<()> {
    with_a_key_each(with_providers, async |one, two| {
        let hash = || keyed_hash("a test", "the same text").unwrap();
        assert_ne!(one.scope(async || hash()).await, two.scope(async || hash()).await);
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        at(one, 1, 1).sign_up("google", ANN).await;
        let person = id(one, ANN).await;
        cy.block(person).await;
        due(one, person).await;
        one.scope(async || leaving::delete_due().await).await.unwrap();
        for app in [one, two] {
            let mut again = at(app, 1, 2);
            again
                .go("google", "sign-in", ANN)
                .await
                .assert_redirect_to("/sign-in/new-login");
            again.create().await.assert_redirect_to("/sign-in/new-login");
        }
        assert_eq!((count(one, "people").await, count(one, "blocked_logins").await), (1, 1));
    })
    .await
}
