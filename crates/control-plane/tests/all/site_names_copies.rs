//! Several people who want the same name at the same moment, and names while something else happens to their account,
//! through two copies of the app (record 0001, Decision 76, and record 0003, Decision 23).

use std::time::Duration;

use crate::support::copies::{delete_account, with_two_copies};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::leaving;
use app::people::{self, Asker};
use app::site_names::rules::Name;
use app::site_names::{self, Changed, KEPT_FOR, Reserved};
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

const ROUNDS: u8 = 12;
const NAMES: &str = "/account/names";

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

/// Someone who is signed in, as a request of theirs says it.
#[derive(Clone, Copy)]
struct Member {
    asker: Asker,
    account: Uuid,
}

/// Sign up through the pages, unless they have, and then act without them: the pages would only add time between
/// two changes that should meet.
async fn member(app: &Application, someone: Someone) -> Member {
    let find = async || {
        let person: Option<Uuid> = db::table("people")
            .filter(col("email").eq(someone.email))
            .value("id")
            .await
            .unwrap();
        person
    };
    if app.scope(find).await.is_none() {
        at(app, 200, u8::try_from(someone.id).unwrap())
            .sign_up("google", someone)
            .await;
    }
    app.scope(async || {
        let person = people::find(id_of(someone.email).await).await.unwrap().unwrap();
        let ip = [127, 0, 0, 1].into();
        Member {
            account: people::personal_account_id(person.id).await.unwrap().unwrap(),
            asker: Asker {
                by: By { person: person.id, ip },
                round: person.session_round,
            },
        }
    })
    .await
}

fn at(app: &Application, round: u8, last: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, round, last].into();
    browser
}

fn name(round: u8) -> Name {
    Name::parse(&format!("bakery-{round}")).unwrap()
}

async fn reserve(app: &Application, member: Member, name: &Name) -> Reserved {
    app.scope(async || site_names::reserve(member.asker, member.account, name).await)
        .await
        .unwrap()
}

async fn release(app: &Application, member: Member, id: Uuid) -> Changed {
    app.scope(async || site_names::release(member.asker, id).await)
        .await
        .unwrap()
}

async fn take_back(app: &Application, member: Member, id: Uuid) -> Changed {
    app.scope(async || site_names::take_back(member.asker, id).await)
        .await
        .unwrap()
}

/// The accounts with a row for this name, with whether each has released it.
async fn holders(app: &Application, name: &Name) -> Vec<(Option<Uuid>, bool)> {
    #[derive(db::FromRow)]
    struct Row {
        account_id: Option<Uuid>,
        released_at: Option<Timestamp>,
    }
    let rows: Vec<Row> = app
        .scope(async || {
            db::table("site_names")
                .select(["account_id", "released_at"])
                .filter(col("name").eq(name.as_str()))
                .get()
                .await
        })
        .await
        .unwrap();
    rows.into_iter()
        .map(|row| (row.account_id, row.released_at.is_some()))
        .collect()
}

async fn logged(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

/// So that the limits, which have tests of their own, stop none of these.
async fn forget_tries(app: &Application) {
    app.scope(async || db::table("rate_limits").delete().await)
        .await
        .unwrap();
}

/// As if this name had been released so long ago that its time ends in so many seconds, by the clock of `app`.
async fn released_until(app: &Application, name: &Name, seconds: i64) {
    app.scope(async || {
        let end = laravel::now().timestamp().as_second() + seconds;
        let released_at = Timestamp::from_second(end - i64::try_from(KEPT_FOR.as_secs()).unwrap()).unwrap();
        db::table("site_names")
            .filter(col("name").eq(name.as_str()))
            .update(values! { released_at: released_at })
            .await
    })
    .await
    .unwrap();
}

fn id_in(reserved: &Reserved) -> Uuid {
    match reserved {
        Reserved::Done(id) => *id,
        other => panic!("it wasn't reserved: {other:?}"),
    }
}

/// A name that is new, and one that was released long ago and whose row still waits for the clean-up, which comes at
/// the same moment.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_people_who_want_a_name_exactly_one_gets_it() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let (ann, bo) = (member(one, ANN).await, member(one, BO).await);
        for round in 0..3 * ROUNDS {
            forget_tries(one).await;
            let name = name(round);
            let was_there = round % 3 != 0;
            if was_there {
                reserve(one, ann, &name).await;
                released_until(one, &name, 0).await;
            }
            let before = logged(one, "site_name_reserved").await;
            let cleans = async {
                if round % 3 == 2 {
                    two.scope(async || site_names::clean_up().await).await.unwrap();
                }
            };
            let (hers, his, ()) = tokio::join!(reserve(one, ann, &name), reserve(two, bo, &name), cleans);
            let winner = match (&hers, &his) {
                (Reserved::Done(_), Reserved::Taken) => ann,
                (Reserved::Taken, Reserved::Done(_)) => bo,
                both => panic!("{both:?} in round {round}"),
            };
            assert_eq!(holders(one, &name).await, [(Some(winner.account), false)]);
            assert_eq!(logged(one, "site_name_reserved").await, before + 1);
        }
    })
    .await
}

/// The same person in two windows gets one reservation, and isn't told that it's somebody else's.
#[tokio::test(flavor = "multi_thread")]
async fn pressing_reserve_twice_gives_one_reservation() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let ann = member(one, ANN).await;
        for round in 0..ROUNDS {
            forget_tries(one).await;
            let name = name(round);
            let both = tokio::join!(reserve(one, ann, &name), reserve(two, ann, &name));
            assert!(
                matches!(
                    both,
                    (Reserved::Done(_), Reserved::Theirs(_)) | (Reserved::Theirs(_), Reserved::Done(_))
                ),
                "{both:?}"
            );
            assert_eq!(holders(one, &name).await, [(Some(ann.account), false)]);
        }
    })
    .await
}

/// While the 7 days last, only the last owner gets it, and once they are over only the others. When the clocks of two
/// copies disagree about that, each lets its own person try, and still only one has it.
#[tokio::test(flavor = "multi_thread")]
async fn taking_back_and_reserving_never_both_succeed() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let (ann, bo) = (member(one, ANN).await, member(one, BO).await);
        two.freeze_second();
        one.freeze_second();
        one.travel(5.seconds());
        for round in 0..4 * ROUNDS {
            forget_tries(one).await;
            let name = name(round);
            let id = id_in(&reserve(one, ann, &name).await);
            // An hour left for both copies, over for both, or over only for the one that Bo uses.
            let left = [3600, -3600, 0, 0][usize::from(round % 4)];
            released_until(one, &name, left).await;
            // Reserving takes a few questions more, so some rounds let it go ahead by as many.
            let takes_back = async {
                for _ in 0..round / 4 {
                    logged(two, "site_name_taken_back").await;
                }
                take_back(two, ann, id).await
            };
            let (back, reserved) = tokio::join!(takes_back, reserve(one, bo, &name));
            let holder = match (back, &reserved) {
                (Changed::Done, Reserved::Taken) if left >= 0 => ann,
                (Changed::NotTheirs, Reserved::Done(_)) if left <= 0 => bo,
                both => panic!("{both:?} with {left} seconds left in round {round}"),
            };
            assert_eq!(
                holders(one, &name).await,
                [(Some(holder.account), false)],
                "round {round}"
            );
        }
    })
    .await
}

/// By the same person in two windows, and by two members of one account.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_is_released_once_and_taken_back_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let (ann, bo) = (member(one, ANN).await, member(one, BO).await);
        one.scope(async || {
            db::table("memberships")
                .insert(values! {
                    account_id: ann.account, person_id: bo.asker.by.person, role: "admin",
                    created_at: laravel::now().timestamp(),
                })
                .await
        })
        .await
        .unwrap();
        for round in 0..2 * ROUNDS {
            forget_tries(one).await;
            let other = if round % 2 == 0 { ann } else { bo };
            let name = name(round);
            let id = id_in(&reserve(one, ann, &name).await);
            let mut both = <[Changed; 2]>::from(tokio::join!(release(one, ann, id), release(two, other, id)));
            both.sort_by_key(|changed| *changed != Changed::Done);
            assert_eq!(both, [Changed::Done, Changed::Already], "round {round}");
            assert_eq!(holders(one, &name).await, [(Some(ann.account), true)]);
            let mut both = <[Changed; 2]>::from(tokio::join!(take_back(one, ann, id), take_back(two, other, id)));
            both.sort_by_key(|changed| *changed != Changed::Done);
            assert_eq!(both, [Changed::Done, Changed::Already], "round {round}");
            assert_eq!(holders(one, &name).await, [(Some(ann.account), false)]);
            let times = u64::from(round) + 1;
            assert_eq!(logged(one, "site_name_released").await, times);
            assert_eq!(logged(one, "site_name_taken_back").await, times);
        }
    })
    .await
}

/// A name that is reserved, released or taken back while the account goes is never left with nobody to release it.
#[tokio::test(flavor = "multi_thread")]
async fn no_name_outlives_its_account() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let bo = member(one, BO).await;
        for round in 0..3 * ROUNDS {
            forget_tries(one).await;
            let ann = member(one, ANN).await;
            let (old, new) = (name(round), name(100 + round));
            let id = id_in(&reserve(one, ann, &old).await);
            if round % 3 == 2 {
                release(one, ann, id).await;
            }
            one.scope(async || {
                let past = laravel::now().timestamp() - Duration::from_secs(2);
                let her = db::table("people").filter(col("id").eq(ann.asker.by.person));
                her.update(values! { delete_at: past }).await
            })
            .await
            .unwrap();
            let changes = async {
                match round % 3 {
                    0 => drop(reserve(two, ann, &new).await),
                    1 => drop(release(two, ann, id).await),
                    _ => drop(take_back(two, ann, id).await),
                }
            };
            // Somebody else gets a name at the same time, which has nothing to do with it.
            let his = name(200 - round);
            let (gone, (), other) = tokio::join!(
                one.scope(async || leaving::delete_due().await),
                changes,
                reserve(two, bo, &his)
            );
            gone.unwrap();
            id_in(&other);
            assert_eq!(holders(one, &old).await, [(None, true)], "round {round}");
            let left = holders(one, &new).await;
            assert!(left.is_empty() || left == [(None, true)], "{left:?} in round {round}");
            assert_eq!(holders(one, &his).await, [(Some(bo.account), false)]);
            assert!(matches!(reserve(two, ann, &new).await, Reserved::Nobody));
        }
    })
    .await
}

/// An account that looks empty is deleted while its owner reserves a name in it.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_gets_a_name_is_not_deleted_as_empty() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (mut reserved, mut deleted) = (0, 0);
        for round in 0..2 * ROUNDS {
            forget_tries(one).await;
            let mut ann = at(one, round, 1);
            ann.go("google", "sign-in", ANN).await;
            if round == 0 {
                ann.create().await;
            }
            let bo = member(two, BO).await;
            ann.connect("google", BO).await.assert_redirect_to("/sign-in/new-login");
            let name = name(round);
            let (his, _) = tokio::join!(
                reserve(two, bo, &name),
                ann.post("/account/logins", &[("delete_empty", "true")])
            );
            let is_there = one
                .scope(async || people::find(bo.asker.by.person).await)
                .await
                .unwrap()
                .is_some();
            match his {
                Reserved::Done(_) => {
                    assert!(is_there, "round {round}");
                    assert_eq!(holders(one, &name).await, [(Some(bo.account), false)]);
                    reserved += 1;
                }
                Reserved::Nobody => {
                    assert!(!is_there, "round {round}");
                    assert!(holders(one, &name).await.is_empty());
                    deleted += 1;
                }
                other => panic!("{other:?} in round {round}"),
            }
            // Bo as a stranger again.
            one.scope(async || {
                delete_account(bo.asker.by.person).await;
                db::table("identities")
                    .filter(col("provider_user_id").eq(BO.id.to_string()))
                    .delete()
                    .await
                    .unwrap();
            })
            .await;
        }
        assert_eq!(reserved + deleted, 2 * ROUNDS);
    })
    .await
}

/// What someone does at the moment they are blocked happened before the block or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_changes_a_name_after_a_block() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut cy = staff(one, CY).await;
        let mut browser = at(two, 201, 1);
        browser.sign_up("google", ANN).await;
        for round in 0..2 * ROUNDS {
            forget_tries(one).await;
            browser.sign_in("google", ANN).await;
            let ann = member(one, ANN).await;
            let (old, new) = (name(round), name(100 + round));
            let id = id_in(&reserve(one, ann, &old).await);
            let person = ann.asker.by.person;
            let page = format!("{NAMES}/{id}");
            let does = async {
                if round % 2 == 0 {
                    browser.post(NAMES, &[("name", new.as_str())]).await
                } else {
                    browser.post(&format!("{page}/release"), &[]).await
                }
            };
            let (blocked, _) = tokio::join!(cy.block(person), does);
            blocked.assert_redirect_to(format!("/staff/people/{person}"));
            let after = (holders(one, &old).await, holders(one, &new).await);
            assert!(matches!(reserve(two, ann, &name(200)).await, Reserved::Nobody));
            assert_eq!(release(two, ann, id).await, Changed::Nobody);
            assert_eq!(take_back(two, ann, id).await, Changed::Nobody);
            assert_eq!((holders(one, &old).await, holders(one, &new).await), after);

            let late: u64 = one
                .scope(async || {
                    let block: Uuid = db::table("audit_log")
                        .filter(col("action").eq("person_blocked"))
                        .order_by(col("id").desc())
                        .value("id")
                        .await
                        .unwrap()
                        .unwrap();
                    // The last ID of that millisecond, because IDs begin with the time.
                    let moment = Uuid::from_u128(block.as_u128() | ((1 << 80) - 1));
                    let hers = db::table("audit_log")
                        .filter(col("person_id").eq(person) & col("id").gt(moment))
                        .filter(col("action").is_in(["site_name_reserved", "site_name_released"]));
                    hers.count().await.unwrap()
                })
                .await;
            assert_eq!(late, 0, "a change after the block in round {round}");
            let block = one.scope(async || app::bans::of(person).await).await.unwrap().unwrap();
            cy.lift(block.id).await;
        }
    })
    .await
}

/// Ten changes an hour, also when they come through both copies at once.
#[tokio::test(flavor = "multi_thread")]
async fn no_more_than_the_limit_get_through_together() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let ann = member(one, ANN).await;
        let mut done = 0;
        for pair in 0..10 {
            let (first, second) = (name(2 * pair), name(2 * pair + 1));
            let both = tokio::join!(reserve(one, ann, &first), reserve(two, ann, &second));
            for reserved in [both.0, both.1] {
                match reserved {
                    Reserved::Done(_) => done += 1,
                    Reserved::TooMany(_) => {}
                    other => panic!("{other:?}"),
                }
            }
        }
        assert_eq!(done, 10);
        let rows = one.scope(async || db::table("site_names").count().await).await.unwrap();
        assert_eq!(rows, 10);
    })
    .await
}
