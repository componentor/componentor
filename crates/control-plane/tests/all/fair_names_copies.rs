//! What staff decide about site names while something else happens at the same moment, through two copies of the app
//! (record 0001, Decision 76, and record 0003, Decisions 50 and 51).

use std::time::Duration;

use crate::support::copies::with_two_copies;
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::fair_names::cases::{self, Case, Decided, Decision, Email, Undone, Warned, Which, Written};
use app::fair_names::signs::Kind;
use app::fair_names::{complaints, reviews};
use app::people::{self, Asker};
use app::site_names::rules::Name;
use app::site_names::{self, KEPT_FOR, Reserved};
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::{Uuid, uuid7};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

const ROUNDS: u8 = 12;

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

/// Someone who is signed in, as a request of theirs says it.
#[derive(Clone, Copy)]
struct Member {
    asker: Asker,
    account: Uuid,
}

async fn member(someone: Someone) -> Member {
    let person = people::find(id_of(someone.email).await).await.unwrap().unwrap();
    let ip = [127, 0, 0, 1].into();
    Member {
        account: people::personal_account_id(person.id).await.unwrap().unwrap(),
        asker: Asker {
            by: By { person: person.id, ip },
            round: person.session_round,
        },
    }
}

/// Sign up through the pages, and then act without them: they would only add time between two changes that should meet.
async fn sign_up(app: &Application, someone: Someone, round: u8) -> Member {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, round, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    app.scope(async || member(someone).await).await
}

/// Two members of staff, one at each copy.
async fn two_staff(one: &Application, two: &Application) -> (Asker, Asker) {
    staff(one, CY).await;
    staff(two, DI).await;
    one.scope(async || (member(CY).await.asker, member(DI).await.asker))
        .await
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

/// So many names, one a week.
async fn give(account: Uuid, start: &str, how_many: u64) -> Vec<Uuid> {
    let mut ids = Vec::new();
    let mut rows = Vec::new();
    for week in 0..how_many {
        let id = uuid7();
        let at = now() - Duration::from_hours(week * 7 * 24);
        rows.push(values! { id: id, name: format!("{start}-{week}"), account_id: account, reserved_at: at });
        ids.push(id);
    }
    db::table("site_names").insert(rows).await.unwrap();
    ids
}

/// An account with a warning about two of its 21 names, whose 14 days are over.
struct Warning {
    owner: Member,
    names: Vec<Uuid>,
    case: Case,
}

async fn warned(app: &Application, staff: Asker, round: u8) -> Warning {
    let owner = sign_up(app, ANN, round).await;
    app.scope(async || {
        let names = give(owner.account, &format!("shop-{round}"), 21).await;
        reviews::look().await.unwrap();
        let review = reviews::of(owner.account).await.unwrap().remove(0);
        let which = Which::These(names[..2].to_vec());
        let Warned::Done(id) = cases::warn(staff, &review, &which, "Why", false).await.unwrap() else {
            panic!("the account can be warned");
        };
        let long_ago = now() - cases::TO_ANSWER - Duration::from_secs(60);
        let case = db::table("name_cases").filter(col("id").eq(id));
        case.update(values! { email_sent_at: long_ago, starts_at: long_ago })
            .await
            .unwrap();
        let case = cases::find(id).await.unwrap().unwrap();
        let names = names[..2].to_vec();
        Warning { owner, names, case }
    })
    .await
}

impl Warning {
    fn release_all(&self) -> Decision {
        Decision::Each {
            release: self.names.clone(),
            keep: Vec::new(),
        }
    }
}

async fn decide(app: &Application, staff: Asker, case: &Case, decision: &Decision) -> Decided {
    app.scope(async || cases::decide(staff, case, decision, false, "Because", false).await)
        .await
        .unwrap()
}

#[derive(Debug, db::FromRow)]
struct Row {
    account_id: Option<Uuid>,
    released_at: Option<Timestamp>,
    released_in: Option<Uuid>,
}

async fn row(app: &Application, id: Uuid) -> Row {
    app.scope(async || {
        db::table("site_names")
            .select(["account_id", "released_at", "released_in"])
            .filter(col("id").eq(id))
            .first()
            .await
    })
    .await
    .unwrap()
    .expect("the reservation is there")
}

async fn logged(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

/// The last entry in the log about this.
async fn last(action: &str) -> Uuid {
    let entries = db::table("audit_log").filter(col("action").eq(action));
    let last = entries.order_by(col("id").desc()).value("id").await.unwrap();
    last.expect("it happened")
}

/// The last ID from the same millisecond, as in `bans_copies.rs`.
fn end_of_the_moment(id: Uuid) -> Uuid {
    Uuid::from_u128(id.as_u128() | ((1 << 80) - 1))
}

/// What the page about a review shows of [`give`] with 21 names.
fn saw() -> reviews::Saw {
    reviews::Saw {
        kinds: vec![Kind::Many],
        names: 21,
    }
}

/// Ann and Bo as if they had never been here.
async fn start_over(app: &Application) {
    app.scope(async || {
        let them: Vec<Uuid> = db::table("people")
            .filter(col("email").is_in([ANN.email, BO.email]))
            .pluck("id")
            .await
            .unwrap();
        for person in them {
            people::delete(person).await.unwrap();
        }
        for table in ["site_names", "name_complaints", "rate_limits"] {
            db::table(table).delete().await.unwrap();
        }
        for table in ["name_reviews", "name_review_signs", "name_cases", "name_case_names"] {
            assert_eq!(db::table(table).count().await.unwrap(), 0, "{table}");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_members_of_staff_decide_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, di) = two_staff(one, two).await;
        let (mut released, mut kept) = (0, 0);
        for round in 0..ROUNDS {
            let warning = warned(one, cy, round).await;
            let before = logged(one, "names_decided").await;
            let each = warning.release_all();
            let (first, second) = tokio::join!(
                decide(one, cy, &warning.case, &each),
                decide(two, di, &warning.case, &Decision::KeepAll)
            );
            assert_eq!(logged(one, "names_decided").await, before + 1);
            let row = row(one, warning.names[0]).await;
            match (first, second) {
                (Decided::Done(2), Decided::Over) => {
                    assert_eq!(row.released_in, Some(warning.case.id));
                    released += 1;
                }
                (Decided::Over, Decided::Done(0)) => {
                    assert_eq!(row.released_at, None);
                    kept += 1;
                }
                other => panic!("{other:?} in round {round}"),
            }
            // Then both undo it, and one says no to an appeal at that moment.
            let case = &warning.case;
            if first != Decided::Over {
                let owner = warning.owner.asker;
                let appealed = one.scope(async || cases::appeal(owner, case.id, "Mine").await).await;
                assert_eq!(appealed.unwrap(), Written::Done);
                let answers = || async { logged(one, "appeal_granted").await + logged(one, "appeal_rejected").await };
                let before = answers().await;
                let (undone, rejected) = tokio::join!(
                    one.scope(async || cases::undo(cy, case, None, "Sorry").await),
                    two.scope(async || cases::reject(di, case, "No").await)
                );
                assert_eq!(undone.unwrap(), Undone::Done { back: 2, free: 0 });
                rejected.unwrap();
                assert_eq!(answers().await, before + 1, "round {round}");
            }
            start_over(one).await;
        }
        assert_eq!(released + kept, ROUNDS);
    })
    .await
}

/// Two who warn the same account, close the same complaint, or say that all is well.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_gets_one_warning_at_a_time() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, di) = two_staff(one, two).await;
        for round in 0..2 * ROUNDS {
            let owner = sign_up(one, ANN, round).await;
            let (review, complaint, names) = one
                .scope(async || {
                    let names = give(owner.account, "shop", 21).await;
                    reviews::look().await.unwrap();
                    complaints::add(cy, "shop-3", "Someone", "It’s mine").await.unwrap();
                    let review = reviews::of(owner.account).await.unwrap().remove(0);
                    let complaint = complaints::of(owner.account).await.unwrap().remove(0);
                    (review, complaint, names)
                })
                .await;
            let which = Which::These(names[..1].to_vec());
            let closes = async |app: &Application, staff| {
                app.scope(async || complaints::close(staff, &complaint, complaints::Decision::Warn, "Why").await)
                    .await
                    .unwrap()
            };
            tokio::join!(
                async {
                    one.scope(async || cases::warn(cy, &review, &which, "Why", false).await)
                        .await
                        .unwrap();
                },
                async {
                    match round % 3 {
                        0 => {
                            let warned = two.scope(async || cases::warn(di, &review, &which, "Why", false).await);
                            warned.await.unwrap();
                        }
                        1 => {
                            closes(two, di).await;
                        }
                        _ => {
                            two.scope(async || reviews::fine(di, &review, &saw(), "Fine").await)
                                .await
                                .unwrap();
                        }
                    }
                }
            );
            let (cases, reviews) = one
                .scope(async || {
                    let cases = cases::of(owner.account).await.unwrap();
                    (cases, reviews::of(owner.account).await.unwrap())
                })
                .await;
            // Either there's a warning, or the account is fine. Never both.
            let is_fine = reviews[0].closed_at.is_some();
            assert_eq!(cases.len(), usize::from(!is_fine), "round {round}");
            start_over(one).await;
        }
    })
    .await
}

/// Whatever the owner does at that moment, it happened before the decision or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_acts_while_staff_decide() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, _) = two_staff(one, two).await;
        for round in 0..4 * ROUNDS {
            let warning = warned(one, cy, round).await;
            let (owner, name) = (warning.owner.asker, warning.names[0]);
            let does = round % 4;
            if does == 1 {
                let released = one.scope(async || site_names::release(owner, name).await).await;
                released.unwrap();
            }
            let written = async {
                two.scope(async || {
                    match does {
                        0 => drop(site_names::release(owner, name).await.unwrap()),
                        1 => drop(site_names::take_back(owner, name).await.unwrap()),
                        2 => people::delete(owner.by.person).await.unwrap(),
                        _ => return Some(cases::answer(owner, warning.case.id, "My shops").await.unwrap()),
                    }
                    None
                })
                .await
            };
            let each = warning.release_all();
            let (decided, written) = tokio::join!(decide(one, cy, &warning.case, &each), written);
            if does == 2 {
                assert!(matches!(decided, Decided::Done(2) | Decided::Over), "{decided:?}");
                let row = row(one, name).await;
                assert!(row.account_id.is_none() && row.released_at.is_some(), "{row:?}");
                // Nothing about a deleted account stays, whoever was first.
                let left = one.scope(async || cases::find(warning.case.id).await).await.unwrap();
                assert!(left.is_none());
            } else if decided == Decided::NewAnswer {
                assert_eq!((does, written), (3, Some(Written::Done)));
                assert_eq!(row(one, name).await.released_at, None);
            } else {
                assert_eq!(decided, Decided::Done(2), "{does}");
                assert!(written.is_none_or(|written| written == Written::Over));
                let row = row(one, name).await;
                assert_eq!(row.released_in, Some(warning.case.id), "{does} in round {round}");
                assert!(row.released_at.is_some());
            }
            start_over(one).await;
        }
    })
    .await
}

/// A name that is reserved at the moment the 14 days start was reserved before.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_reserves_a_name_once_the_days_have_started() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, _) = two_staff(one, two).await;
        for round in 0..2 * ROUNDS {
            let warning = warned(one, cy, round).await;
            let (owner, case) = (warning.owner, &warning.case);
            let not_yet = async || {
                let this = db::table("name_cases").filter(col("id").eq(case.id));
                this.update(values! { email_sent_at: None::<Timestamp>, starts_at: None::<Timestamp> })
                    .await
            };
            one.scope(not_yet).await.unwrap();
            let name = |last: &str| Name::parse(&format!("late-{round}-{last}")).unwrap();
            let reserve = async |last: &str| {
                let reserved = two.scope(async || site_names::reserve(owner.asker, owner.account, &name(last)).await);
                reserved.await.unwrap()
            };
            let (noted, reserved) = tokio::join!(
                one.scope(async || cases::note_email(cy, case, Email::Sent).await),
                reserve("a")
            );
            assert_eq!(noted.unwrap(), cases::Noted::Done);
            match reserved {
                Reserved::Done(_) => {
                    let (reserved, started) = one
                        .scope(async || (last("site_name_reserved").await, last("warning_email_sent").await))
                        .await;
                    assert!(reserved < end_of_the_moment(started), "round {round}");
                }
                Reserved::Warned(_) => {}
                other => panic!("{other:?}"),
            }
            assert!(matches!(reserve("b").await, Reserved::Warned(_)));
            start_over(one).await;
        }
    })
    .await
}

/// The job runs in both copies while the owner releases names and staff close the review.
#[tokio::test(flavor = "multi_thread")]
async fn the_job_lists_an_account_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, _) = two_staff(one, two).await;
        for round in 0..2 * ROUNDS {
            let owner = sign_up(one, ANN, round).await;
            let names = one.scope(async || give(owner.account, "shop", 21).await).await;
            let look = async |app: &Application| app.scope(async || reviews::look().await).await.unwrap();
            let both = async { tokio::join!(look(one), look(two)) };
            if round % 2 == 0 {
                let releases = two.scope(async || site_names::release(owner.asker, names[0]).await);
                let (_, released) = tokio::join!(both, releases);
                released.unwrap();
            } else {
                both.await;
                let review = one
                    .scope(async || reviews::of(owner.account).await.unwrap().remove(0))
                    .await;
                let both = async { tokio::join!(look(one), look(two)) };
                let fine = one.scope(async || reviews::fine(cy, &review, &saw(), "Fine").await);
                let (_, fine) = tokio::join!(both, fine);
                assert_eq!(fine.unwrap(), reviews::Closed::Done);
            }
            let all = one.scope(async || reviews::of(owner.account).await).await.unwrap();
            assert!(all.len() <= 1, "{} reviews in round {round}", all.len());
            // A closed review isn't written to any more, and has one line for each sign.
            for review in &all {
                assert_eq!(review.closed_at.is_some(), round % 2 == 1);
                let signs = one.scope(async || reviews::signs_of(review.id).await).await.unwrap();
                assert_eq!(signs.len(), 1);
            }
            start_over(one).await;
        }
    })
    .await
}

/// The 7 days end while staff undo a release and someone else asks for the name.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_goes_to_one_of_them_when_the_seven_days_end() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, _) = two_staff(one, two).await;
        for round in 0..ROUNDS {
            let warning = warned(one, cy, round).await;
            let bo = sign_up(two, BO, round).await;
            decide(one, cy, &warning.case, &warning.release_all()).await;
            // Over now, a second ago or in a second.
            one.scope(async || {
                let free = now() - KEPT_FOR + Duration::from_secs(u64::from(round % 3)) - Duration::from_secs(1);
                let names = db::table("site_names").filter(col("released_in").eq(warning.case.id));
                names.update(values! { released_at: free }).await
            })
            .await
            .unwrap();
            let name = Name::parse(&format!("shop-{round}-0")).unwrap();
            let (undone, reserved) = tokio::join!(
                one.scope(async || cases::undo(cy, &warning.case, None, "Sorry").await),
                two.scope(async || site_names::reserve(bo.asker, bo.account, &name).await)
            );
            let (undone, reserved) = (undone.unwrap(), reserved.unwrap());
            let holders: Vec<Uuid> = one
                .scope(async || {
                    db::table("site_names")
                        .filter(col("name").eq(name.as_str()) & col("released_at").is_null())
                        .pluck("account_id")
                        .await
                })
                .await
                .unwrap();
            let expected = match (undone, matches!(reserved, Reserved::Done(_))) {
                (Undone::Done { back: 2, .. }, false) => vec![warning.owner.account],
                // The 7 days ended when this name was back already, but the other one wasn't yet.
                (Undone::Done { back: 1, free: 1 }, false) => vec![warning.owner.account],
                (Undone::Over | Undone::Done { back: 1, free: 1 }, true) => vec![bo.account],
                (Undone::Over, false) => Vec::new(),
                other => panic!("{other:?} in round {round}"),
            };
            assert_eq!(holders, expected, "round {round}");
            start_over(one).await;
        }
    })
    .await
}

/// The owner appeals at the last moment, while someone else asks for the name and the clean-up runs.
#[tokio::test(flavor = "multi_thread")]
async fn an_appeal_at_the_last_moment_keeps_the_name_or_comes_too_late() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, di) = two_staff(one, two).await;
        for round in 0..2 * ROUNDS {
            let warning = warned(one, cy, round).await;
            let bo = sign_up(two, BO, round).await;
            decide(one, cy, &warning.case, &warning.release_all()).await;
            // Over now, a second ago or in a second.
            one.scope(async || {
                let free = now() - KEPT_FOR + Duration::from_secs(u64::from(round % 3)) - Duration::from_secs(1);
                let names = db::table("site_names").filter(col("released_in").eq(warning.case.id));
                names.update(values! { released_at: free }).await
            })
            .await
            .unwrap();
            let name = Name::parse(&format!("shop-{round}-0")).unwrap();
            let reserve = async || {
                let reserved = two.scope(async || site_names::reserve(bo.asker, bo.account, &name).await);
                matches!(reserved.await.unwrap(), Reserved::Done(_))
            };
            let owner = warning.owner.asker;
            let (appealed, reserved, cleaned) = tokio::join!(
                one.scope(async || cases::appeal(owner, warning.case.id, "Mine").await),
                reserve(),
                one.scope(async || site_names::clean_up().await)
            );
            assert_eq!(appealed.unwrap(), Written::Done);
            cleaned.unwrap();
            let waits = one
                .scope(async || {
                    let these = col("name").eq(name.as_str()) & col("appealed_in").eq(warning.case.id);
                    db::table("site_names").filter(these).exists().await
                })
                .await
                .unwrap();
            assert!(!(waits && reserved), "round {round}");
            // Whoever was first, it stays so: a name that waits is nobody's, long after the 7 days.
            if waits {
                one.scope(async || {
                    let names = db::table("site_names").filter(col("released_in").eq(warning.case.id));
                    names.update(values! { released_at: now() - 2 * KEPT_FOR }).await
                })
                .await
                .unwrap();
                assert!(!reserve().await, "round {round}");
                // Then the answer comes while someone asks for it again.
                let case = one
                    .scope(async || cases::find(warning.case.id).await)
                    .await
                    .unwrap()
                    .unwrap();
                let (rejected, _) = tokio::join!(one.scope(async || cases::reject(di, &case, "No").await), reserve());
                assert_eq!(rejected.unwrap(), cases::Rejected::Done);
            }
            if !reserved {
                reserve().await;
            }
            let holders: Vec<Uuid> = one
                .scope(async || {
                    let these = col("name").eq(name.as_str()) & col("released_at").is_null();
                    db::table("site_names").filter(these).pluck("account_id").await
                })
                .await
                .unwrap();
            assert_eq!(holders, [bo.account], "round {round}");
            start_over(one).await;
        }
    })
    .await
}

/// Whoever was first: nothing about an account that is gone stays, or nobody could ever decide or forget it.
#[tokio::test(flavor = "multi_thread")]
async fn a_warning_never_outlives_its_account() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let (cy, _) = two_staff(one, two).await;
        for round in 0..2 * ROUNDS {
            let owner = sign_up(one, ANN, round).await;
            let person = owner.asker.by.person;
            let (review, complaint, names) = one
                .scope(async || {
                    let names = give(owner.account, "shop", 21).await;
                    reviews::look().await.unwrap();
                    complaints::add(cy, "shop-3", "Someone", "It’s mine").await.unwrap();
                    let due = db::table("people").filter(col("id").eq(person));
                    due.update(values! { delete_at: now() - Duration::from_secs(60) })
                        .await
                        .unwrap();
                    let review = reviews::of(owner.account).await.unwrap().remove(0);
                    let complaint = complaints::of(owner.account).await.unwrap().remove(0);
                    (review, complaint, names)
                })
                .await;
            let act = one.scope(async || {
                if round % 2 == 0 {
                    let which = Which::These(names[..1].to_vec());
                    cases::warn(cy, &review, &which, "Why", false).await.unwrap();
                } else {
                    let freeze = complaints::Decision::Freeze;
                    complaints::close(cy, &complaint, freeze, "Why").await.unwrap();
                }
            });
            let (_, deleted) = tokio::join!(act, two.scope(async || app::leaving::delete_due().await));
            deleted.unwrap();
            let left = one
                .scope(async || {
                    let mut left = Vec::new();
                    for table in ["name_cases", "name_case_names", "name_reviews", "name_review_signs"] {
                        left.push(db::table(table).count().await.unwrap());
                    }
                    left
                })
                .await;
            assert_eq!(left, [0; 4], "round {round}");
            start_over(one).await;
        }
    })
    .await
}
