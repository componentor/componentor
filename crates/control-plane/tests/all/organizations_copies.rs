//! Changes to an organization that meet, through two copies of the app (record 0001, Decision 76).

use crate::support::copies::with_two_copies;
use crate::support::mailbox::{self, Mailbox};
use crate::support::organizations::{asker, role_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, REASON, staff};
use crate::support::stand_in::SETTINGS;
use app::bans;
use app::organizations::ending::{self, Started};
use app::organizations::invitations::{self, Accepted, Made};
use app::organizations::members::{self, Changed};
use app::organizations::ownership::{self, Answered, Asked};
use app::organizations::stops::{self, Stopped};
use app::organizations::{self, Created};
use app::people::{self, Asker};
use app::roles::Role;
use app::site_names::rules::Name;
use app::site_names::{self, Reserved};
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;
use laravel::str::{Uuid, uuid7};
use laravel::time::ToSpan;

const ROUNDS: u8 = 12;

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

/// Two copies that have a supplier of email. Nothing sends by itself.
async fn with_email(test: impl AsyncFnOnce(&Application, &Application)) -> laravel::Result<()> {
    let mailbox = Mailbox::default();
    let copy = || mailbox::configure(&mailbox);
    componentor_accounts::testing::copies::with_two_copies(copy, env!("CARGO_MANIFEST_DIR"), test).await
}

async fn sign_up(app: &Application, everyone: &[Someone]) {
    for someone in everyone {
        Browser::new(app).sign_up("google", *someone).await;
    }
}

/// A new organization of Ann's. The one of the round before is gone, and nobody has used up a limit.
async fn organize() -> Uuid {
    let ann = asker(ANN).await;
    for old in organizations::of(ann.by.person).await.unwrap() {
        organizations::delete(ann, old.id).await.unwrap().unwrap();
    }
    db::table("rate_limits").delete().await.unwrap();
    db::table("site_names").delete().await.unwrap();
    match organizations::create(asker(ANN).await, "Bakers").await.unwrap() {
        Created::Done(id) => id,
        other => panic!("{other:?}"),
    }
}

async fn invite(by: Someone, organization: Uuid, role: Role) -> Uuid {
    match invitations::make(asker(by).await, organization, role).await.unwrap() {
        Made::Done { id, .. } => id,
        other => panic!("{other:?}"),
    }
}

async fn join(someone: Someone, organization: Uuid, role: Role) {
    let invitation = invite(ANN, organization, role).await;
    let accepted = invitations::accept(asker(someone).await, invitation).await.unwrap();
    assert_eq!(accepted, Accepted::Done(organization));
}

async fn roles(app: &Application, organization: Uuid) -> Vec<String> {
    let list = async || members::list(organization).await.unwrap();
    let mut roles: Vec<String> = app.scope(list).await.into_iter().map(|member| member.role).collect();
    roles.sort();
    roles
}

#[tokio::test(flavor = "multi_thread")]
async fn two_owners_who_go_at_once_leave_one_behind() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        for round in 0..2 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Owner).await).await;
            let (ann, bo) = one.scope(async || (asker(ANN).await, asker(BO).await)).await;
            let first = one.scope(async || match round % 3 {
                0 => members::leave(ann, id, true).await,
                1 => members::set_role(ann, id, ann.by.person, Role::Member, true).await,
                // Each takes the other out.
                _ => members::set_role(ann, id, bo.by.person, Role::Member, true).await,
            });
            let second = two.scope(async || match round % 3 {
                0 | 1 => members::leave(bo, id, true).await,
                _ => members::set_role(bo, id, ann.by.person, Role::Member, true).await,
            });
            let (first, second) = tokio::join!(first, second);
            let done = [first.unwrap(), second.unwrap()];
            assert_eq!(
                done.iter().filter(|done| **done == Changed::Done).count(),
                1,
                "{done:?} in round {round}"
            );
            let owners = roles(one, id).await.into_iter().filter(|role| role == "owner").count();
            assert_eq!(owners, 1, "round {round}");
            // Whoever is left ends it, so that the next round starts without it.
            one.scope(async || {
                let owner = if organizations::find(ann.by.person, id)
                    .await
                    .unwrap()
                    .is_some_and(|it| it.role == Some(Role::Owner))
                {
                    ANN
                } else {
                    BO
                };
                organizations::delete(asker(owner).await, id).await.unwrap().unwrap();
            })
            .await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_with_one_link_and_one_joins() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO, CY]).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            let link = one.scope(async || invite(ANN, id, Role::Admin).await).await;
            let (bo, cy) = one.scope(async || (asker(BO).await, asker(CY).await)).await;
            // Bo also presses twice.
            let accept =
                async |app: &Application, by: Asker| app.scope(async || invitations::accept(by, link).await).await;
            let answers = tokio::join!(accept(one, bo), accept(two, cy), accept(two, bo));
            let answers = [answers.0.unwrap(), answers.1.unwrap(), answers.2.unwrap()];
            let done = answers.iter().filter(|answer| **answer == Accepted::Done(id)).count();
            assert_eq!(done, 1, "{answers:?} in round {round}");
            assert_eq!(roles(one, id).await, ["admin", "owner"]);
        }
    })
    .await
}

/// Whatever ends a link, someone either was in before it, or never gets in.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_joins_after_the_link_has_ended() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO, CY]).await;
        for round in 0..3 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Admin).await).await;
            let link = one.scope(async || invite(BO, id, Role::Member).await).await;
            let (ann, bo, cy) = one
                .scope(async || (asker(ANN).await, asker(BO).await, asker(CY).await))
                .await;
            let end = one.scope(async || match round % 3 {
                0 => invitations::cancel(ann, id, link).await.unwrap() == Ok(true),
                1 => members::remove(ann, id, bo.by.person, true).await.unwrap() == Changed::Done,
                _ => organizations::delete(ann, id).await.unwrap().is_ok(),
            });
            let accept = two.scope(async || invitations::accept(cy, link).await.unwrap());
            let (ended, accepted) = tokio::join!(end, accept);
            let joined = accepted == Accepted::Done(id);
            assert!(joined || accepted == Accepted::Over, "{accepted:?}");
            if round % 3 == 0 {
                assert_ne!(ended, joined, "cancelled and used in round {round}");
            } else {
                assert!(ended);
            }
            let left = roles(one, id).await;
            let cy_is_in = left.iter().any(|role| role == "member");
            assert_eq!(cy_is_in, joined && round % 3 != 2, "{left:?} in round {round}");
            // Once more, now that it's surely over.
            let again = one
                .scope(async || invitations::accept(asker(CY).await, link).await.unwrap())
                .await;
            assert_eq!(again, Accepted::Over);
        }
        let orphans = one.scope(async || {
            let accounts = db::table("accounts").select(["id"]);
            let lost = db::table("memberships").filter(col("account_id").is_not_in(accounts));
            lost.count().await.unwrap()
        });
        assert_eq!(orphans.await, 0);
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_block_and_a_link_that_meet() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            let link = one.scope(async || invite(ANN, id, Role::Admin).await).await;
            let (ann, bo, cy) = one
                .scope(async || (asker(ANN).await, asker(BO).await, asker(CY).await))
                .await;
            // Whoever made it is blocked, or whoever uses it.
            let person = if round % 2 == 0 { ann.by.person } else { bo.by.person };
            let block = one.scope(async || bans::block(cy, person, REASON, true).await);
            let accept = two.scope(async || invitations::accept(bo, link).await.unwrap());
            let (blocked, _) = tokio::join!(block, accept);
            blocked.unwrap();
            // It was before the block, or it's not there.
            let again = one
                .scope(async || invitations::accept(asker(BO).await, link).await.unwrap())
                .await;
            assert_eq!(again, Accepted::Over, "round {round}");
            one.scope(async || {
                db::table("bans").delete().await.unwrap();
                db::table("blocked_logins").delete().await.unwrap();
            })
            .await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_and_the_end_of_its_organization_that_meet() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        let name = Name::parse("bakery").unwrap();
        for round in 0..2 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Admin).await).await;
            let (ann, bo, cy) = one
                .scope(async || (asker(ANN).await, asker(BO).await, asker(CY).await))
                .await;
            let stops = round % 2 == 0;
            let end = one.scope(async || {
                if stops {
                    let stopped = stops::stop(cy, id, REASON, true).await.unwrap();
                    assert_eq!(stopped, Stopped::Done);
                } else {
                    organizations::delete(ann, id).await.unwrap().unwrap();
                }
            });
            let reserve = two.scope(async || site_names::reserve(bo, id, &name).await.unwrap());
            let ((), reserved) = tokio::join!(end, reserve);
            let reserved = matches!(reserved, Reserved::Done(_));
            let (kept, of_nobody): (u64, u64) = one
                .scope(async || {
                    let of = |held: bool| {
                        let names = db::table("site_names");
                        if held {
                            names.filter(col("account_id").eq(id))
                        } else {
                            names.filter(col("account_id").is_null() & col("released_at").is_not_null())
                        }
                    };
                    (of(true).count().await.unwrap(), of(false).count().await.unwrap())
                })
                .await;
            let expected = match (reserved, stops) {
                (false, _) => (0, 0),
                (true, true) => (1, 0),
                (true, false) => (0, 1),
            };
            assert_eq!((kept, of_nobody), expected, "round {round}");
            if stops {
                let other = Name::parse("cakes").unwrap();
                let after = one
                    .scope(async || site_names::reserve(bo, id, &other).await.unwrap())
                    .await;
                assert!(matches!(after, Reserved::Stopped), "round {round}");
            }
        }
    })
    .await
}

/// Bo answers in two windows whether to be an owner.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_counts_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Admin).await).await;
            let (ann, bo, cy) = one
                .scope(async || (asker(ANN).await, asker(BO).await, asker(CY).await))
                .await;
            one.scope(async || bans::block(cy, ann.by.person, REASON, true).await.unwrap())
                .await;
            one.scope(async || ownership::ask(cy, id, true).await.unwrap()).await;
            let answer = async |app: &Application, agrees: bool| {
                app.scope(async || ownership::answer(bo, id, agrees).await.unwrap())
                    .await
            };
            let answers = tokio::join!(answer(one, true), answer(two, round % 2 == 0));
            let answers = [answers.0, answers.1];
            let counted = answers
                .iter()
                .filter(|answer| matches!(answer, Answered::Accepted | Answered::Declined))
                .count();
            assert_eq!(counted, 1, "{answers:?} in round {round}");
            let is_owner = answers.contains(&Answered::Accepted);
            let owners = roles(one, id).await.into_iter().filter(|role| role == "owner").count();
            assert_eq!(owners, 1 + usize::from(is_owner));
            one.scope(async || {
                db::table("bans").delete().await.unwrap();
                db::table("blocked_logins").delete().await.unwrap();
            })
            .await;
        }
    })
    .await
}

/// Ten a day, also through two copies and for organizations and links together.
#[tokio::test(flavor = "multi_thread")]
async fn the_limit_holds_for_many_at_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN]).await;
        let id = one.scope(organize).await;
        let ann = one.scope(async || asker(ANN).await).await;
        for _ in 0..8 {
            let make = one.scope(async || invitations::make(ann, id, Role::Member).await.unwrap());
            let create = two.scope(async || organizations::create(ann, "Another").await.unwrap());
            tokio::join!(make, create);
        }
        let made = one.scope(async || {
            let organizations = db::table("accounts").filter(col("kind").eq("organization"));
            organizations.count().await.unwrap() + db::table("invitations").count().await.unwrap()
        });
        assert_eq!(made.await, 10);
    })
    .await
}

/// Both owners are blocked, and both accounts go at the same moment. The last one takes the organization along.
#[tokio::test(flavor = "multi_thread")]
async fn two_blocked_owners_who_go_at_once_leave_nothing() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            sign_up(one, &[ANN, BO]).await;
            let (ann, bo) = one
                .scope(async || {
                    let id = organize().await;
                    join(BO, id, Role::Owner).await;
                    let both = (asker(ANN).await.by.person, asker(BO).await.by.person);
                    for person in [both.0, both.1] {
                        let now = laravel::now().timestamp();
                        db::table("bans")
                            .insert(values! {
                                id: uuid7(), person_id: person, reason: "x", banned_by: uuid7(), banned_at: now,
                            })
                            .await
                            .unwrap();
                        let them = db::table("people").filter(col("id").eq(person));
                        them.update(values! { delete_at: now - std::time::Duration::from_secs(2) })
                            .await
                            .unwrap();
                    }
                    both
                })
                .await;
            let due = async |app: &Application| app.scope(async || app::leaving::delete_due().await.unwrap()).await;
            tokio::join!(due(one), due(two));
            // Each may have been skipped once while the other copy had it.
            due(one).await;
            one.scope(async || {
                for table in ["people", "accounts", "memberships"] {
                    assert_eq!(db::table(table).count().await.unwrap(), 0, "{table} in round {round}");
                }
                let dropped = db::table("audit_log")
                    .filter(col("action").eq("deletion_dropped") & col("person_id").is_in([ann, bo]));
                assert_eq!(dropped.count().await.unwrap(), 0, "round {round}");
                db::table("bans").delete().await.unwrap();
                db::table("blocked_logins").delete().await.unwrap();
            })
            .await;
        }
    })
    .await
}

/// Staff ask Bo to be an owner while his account is being deleted.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_asks_someone_who_is_gone() -> laravel::Result<()> {
    with_email(async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        let id = one.scope(organize).await;
        let (bo, cy) = one
            .scope(async || {
                join(BO, id, Role::Admin).await;
                let cy = asker(CY).await;
                let ann = asker(ANN).await.by.person;
                bans::block(cy, ann, REASON, true).await.unwrap();
                let bo = asker(BO).await.by.person;
                let past = laravel::now().timestamp() - std::time::Duration::from_secs(2);
                let them = db::table("people").filter(col("id").eq(bo));
                them.update(values! { delete_at: past }).await.unwrap();
                (bo, cy)
            })
            .await;
        let asked = tokio::sync::Notify::new();
        let ask = one.scope(async || {
            db::transaction(async |_| {
                assert_eq!(ownership::ask(cy, id, true).await?, Asked::Done);
                asked.notify_one();
                // The deletion comes as far as it can before this is stored. It passes too if it's slower than that,
                // but then it has shown nothing.
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                Ok(())
            })
            .await
            .unwrap();
        });
        let go = async {
            asked.notified().await;
            two.scope(async || app::leaving::delete_due().await.unwrap()).await;
        };
        tokio::join!(ask, go);
        one.scope(async || {
            // On SQLite, the deletion may have given up on the lock.
            app::leaving::delete_due().await.unwrap();
            assert!(people::find(bo).await.unwrap().is_none());
            let to_owners = db::table("emails").filter(col("kind").eq("owner_wanted"));
            assert_eq!(to_owners.count().await.unwrap(), 0);
            // Nobody is left to ask, so it's over too.
            organizations::clean_up().await.unwrap();
            assert_eq!(db::table("owner_searches").count().await.unwrap(), 0);
        })
        .await;
    })
    .await
}

/// Ann's check is too old to change an owner. Bo is an admin when her page is sent, and becomes an owner at that moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_stale_check_never_takes_a_role_from_an_owner() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        sign_up(two, &[BO, CY]).await;
        let mut ann = Browser::new(one);
        ann.sign_up("google", ANN).await;
        for round in 0..3 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || {
                join(BO, id, Role::Admin).await;
                join(CY, id, Role::Owner).await;
            })
            .await;
            let (bo, cy) = one.scope(async || (asker(BO).await.by.person, asker(CY).await)).await;
            // Signed in again, and long ago.
            ann.cookie = None;
            ann.go("google", "sign-in", ANN).await;
            one.travel(11.minutes());
            let removes = round % 2 == 0;
            let demote = async {
                match removes {
                    true => ann.take_out(id, bo).await,
                    false => ann.give_role(id, bo, "member").await,
                }
            };
            let promote = two.scope(async || {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round % 12) * 300)).await;
                members::set_role(cy, id, bo, Role::Owner, true).await.unwrap()
            });
            let (_, promoted) = tokio::join!(demote, promote);
            // Whichever came first, he is an owner after it, or was gone before he could be one.
            let now_he_is = one.scope(async || role_of(bo, id).await).await;
            match promoted {
                Changed::Done => assert_eq!(now_he_is.as_deref(), Some("owner"), "round {round}"),
                other => assert_eq!((other, now_he_is), (Changed::NoSuchMember, None), "round {round}"),
            }
        }
    })
    .await
}

/// Who is an owner is known only behind the lock, so that is where a stale check is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_stale_check_changes_no_owner() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, _| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        one.scope(async || {
            let id = organize().await;
            join(BO, id, Role::Admin).await;
            let (ann, bo) = (asker(ANN).await, asker(BO).await.by.person);
            let up = members::set_role(ann, id, bo, Role::Owner, false).await.unwrap();
            assert_eq!(up, Changed::NeedsFreshCheck);
            members::set_role(ann, id, bo, Role::Owner, true).await.unwrap();
            for refused in [
                members::set_role(ann, id, bo, Role::Member, false).await.unwrap(),
                members::remove(ann, id, bo, false).await.unwrap(),
                members::leave(ann, id, false).await.unwrap(),
            ] {
                assert_eq!(refused, Changed::NeedsFreshCheck);
            }
            assert_eq!(role_of(bo, id).await.as_deref(), Some("owner"));
            // Someone who couldn't do it anyway is told that, and isn't sent to a check first.
            members::set_role(ann, id, bo, Role::Admin, true).await.unwrap();
            let bo = asker(BO).await;
            let not_his = members::remove(bo, id, ann.by.person, false).await.unwrap();
            assert_eq!(not_his, Changed::Refused(organizations::Refused::NotAllowed));
        })
        .await;
    })
    .await
}

/// Ann is blocked, Bo has said no, and the 30 days are over. Nobody else is asked. Gives Ann's block.
async fn an_end_that_is_due(id: Uuid) -> bans::Ban {
    let (ann, cy) = (asker(ANN).await.by.person, asker(CY).await);
    bans::block(cy, ann, REASON, true).await.unwrap();
    assert_eq!(ownership::ask(cy, id, true).await.unwrap(), Asked::Done);
    let answer = ownership::answer(asker(BO).await, id, false).await.unwrap();
    assert_eq!(answer, Answered::Declined);
    assert_eq!(ending::start(cy, id, true).await.unwrap(), Started::Done);
    let past = laravel::now().timestamp() - std::time::Duration::from_secs(2);
    is_due_at(past).await;
    bans::of(ann).await.unwrap().unwrap()
}

async fn is_due_at(day: laravel::time::Timestamp) {
    db::table("owner_searches")
        .update(values! { ends_at: day })
        .await
        .unwrap();
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// As many as there are now, and none left for the next round.
async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action));
    entries.delete().await.unwrap()
}

async fn unblock_everyone() {
    db::table("bans").delete().await.unwrap();
    db::table("blocked_logins").delete().await.unwrap();
}

/// Bo changes his mind, or Ann's block is lifted, at the moment the organization is deleted. Either it stays with an
/// owner who can act, or it's gone with everything in it.
#[tokio::test(flavor = "multi_thread")]
async fn an_owner_at_the_last_moment_or_none() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        for round in 0..2 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Member).await).await;
            let ban = one.scope(async || an_end_that_is_due(id).await).await;
            one.scope(async || logged("organization_deleted").await).await;
            let (bo, cy) = one.scope(async || (asker(BO).await, asker(CY).await)).await;
            let look = one.scope(async || organizations::clean_up().await.unwrap());
            let save = two.scope(async || match round % 2 {
                0 => ownership::answer(bo, id, true).await.unwrap() == Answered::Accepted,
                _ => bans::lift(cy, &ban, "A mistake").await.unwrap() == bans::Lifted::Done,
            });
            let ((), saved) = tokio::join!(look, save);
            one.scope(async || {
                // On SQLite, the clean-up may have given up on the lock.
                organizations::clean_up().await.unwrap();
                for table in ["owner_searches", "owner_refusals"] {
                    assert_eq!(count(table).await, 0, "{table} in round {round}");
                }
                let is_there = organizations::for_staff(id).await.unwrap().is_some();
                let (deleted, dropped) = (
                    logged("organization_deleted").await,
                    logged("organization_end_dropped").await,
                );
                assert_eq!((deleted, dropped), (u64::from(!is_there), u64::from(is_there)));
                // The block is lifted also when it was too late for the organization.
                if round % 2 == 0 {
                    assert_eq!(is_there, saved, "round {round}");
                }
                let members = members::list(id).await.unwrap().len();
                assert_eq!(members, if is_there { 2 } else { 0 }, "round {round}");
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn two_copies_delete_an_organization_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Member).await).await;
            one.scope(async || an_end_that_is_due(id).await).await;
            one.scope(async || logged("organization_deleted").await).await;
            let look = async |app: &Application| app.scope(async || organizations::clean_up().await.unwrap()).await;
            tokio::join!(look(one), look(two));
            look(one).await;
            one.scope(async || {
                assert_eq!(logged("organization_deleted").await, 1, "round {round}");
                assert!(organizations::for_staff(id).await.unwrap().is_none());
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}

/// Bo and Di are asked at the same time, and both say yes at the same moment. The first one gets it.
#[tokio::test(flavor = "multi_thread")]
async fn two_who_say_yes_at_once_make_one_owner() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO, DI]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || {
                join(BO, id, Role::Member).await;
                join(DI, id, Role::Billing).await;
                let (ann, cy) = (asker(ANN).await.by.person, asker(CY).await);
                bans::block(cy, ann, REASON, true).await.unwrap();
                assert_eq!(ownership::ask(cy, id, true).await.unwrap(), Asked::Done);
            })
            .await;
            let (bo, di) = one.scope(async || (asker(BO).await, asker(DI).await)).await;
            let (first, second) = tokio::join!(
                one.scope(async || ownership::answer(bo, id, true).await.unwrap()),
                two.scope(async || ownership::answer(di, id, true).await.unwrap()),
            );
            assert!(
                matches!(
                    (first, second),
                    (Answered::Accepted, Answered::Over) | (Answered::Over, Answered::Accepted)
                ),
                "round {round}: {first:?} and {second:?}"
            );
            // Ann is still one too.
            let mut roles = roles(one, id).await;
            roles.retain(|role| role == "owner");
            assert_eq!(roles.len(), 2, "round {round}");
            one.scope(async || {
                assert_eq!(count("owner_searches").await, 0);
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}

/// Two members of staff press at the same moment: both begin to ask, both start the end, or one stops what the other
/// goes on with.
#[tokio::test(flavor = "multi_thread")]
async fn staff_who_decide_at_once_start_one_end() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let (_cy, _di) = (staff(one, CY).await, staff(one, DI).await);
        for round in 0..2 * ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Member).await).await;
            let (ann, bo, cy, di) = one
                .scope(async || {
                    let ann = asker(ANN).await.by.person;
                    (ann, asker(BO).await, asker(CY).await, asker(DI).await)
                })
                .await;
            one.scope(async || bans::block(cy, ann, REASON, true).await.unwrap())
                .await;
            let asked = tokio::join!(
                one.scope(async || ownership::ask(cy, id, true).await.unwrap()),
                two.scope(async || ownership::ask(di, id, true).await.unwrap()),
            );
            assert!(
                matches!(asked, (Asked::Done, Asked::Already) | (Asked::Already, Asked::Done)),
                "round {round}: {asked:?}"
            );
            one.scope(async || ownership::answer(bo, id, false).await.unwrap())
                .await;
            let start = one.scope(async || ending::start(cy, id, true).await.unwrap() == Started::Done);
            let other = two.scope(async || match round % 2 {
                0 => ending::start(di, id, true).await.unwrap() == Started::Done,
                _ => ownership::stop(di, id).await.unwrap() == Some(true),
            });
            let (started, other) = tokio::join!(start, other);
            one.scope(async || {
                if round % 2 == 0 {
                    assert_ne!(started, other, "round {round}");
                    assert_eq!(count("owner_searches").await, 1, "round {round}");
                } else {
                    assert!(other, "round {round}");
                    assert_eq!(count("owner_searches").await, 0, "round {round}");
                }
                db::table("owner_searches").delete().await.unwrap();
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}

/// Di uses a link at the moment the 30 days start. She is in before that, or not at all, and can't be the owner.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_slips_in_when_the_30_days_start() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO, DI]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            let (bo, cy, di, link) = one
                .scope(async || {
                    join(BO, id, Role::Admin).await;
                    let (ann, bo, cy) = (asker(ANN).await.by.person, asker(BO).await, asker(CY).await);
                    let Made::Done { id: link, .. } = invitations::make(bo, id, Role::Member).await.unwrap() else {
                        panic!("no link");
                    };
                    bans::block(cy, ann, REASON, true).await.unwrap();
                    ownership::ask(cy, id, true).await.unwrap();
                    ownership::answer(bo, id, false).await.unwrap();
                    organizations::clean_up().await.unwrap();
                    (bo, cy, asker(DI).await, link)
                })
                .await;
            let (started, joined) = tokio::join!(
                one.scope(async || ending::start(cy, id, true).await.unwrap()),
                two.scope(async || invitations::accept(di, link).await.unwrap()),
            );
            assert_eq!(started, Started::Done, "round {round}");
            assert!(
                matches!(joined, Accepted::Done(_) | Accepted::Closed),
                "round {round}: {joined:?}"
            );
            one.scope(async || {
                let members = members::list(id).await.unwrap().len();
                assert_eq!(members, if joined == Accepted::Closed { 2 } else { 3 }, "round {round}");
                assert_ne!(ownership::answer(di, id, true).await.unwrap(), Answered::Accepted);
                assert_eq!(ownership::answer(bo, id, true).await.unwrap(), Answered::Accepted);
                unblock_everyone().await;
                db::table("rate_limits").delete().await.unwrap();
            })
            .await;
        }
    })
    .await
}

/// Two copies look at the moment the admins' time is over. The others are asked once.
#[tokio::test(flavor = "multi_thread")]
async fn two_copies_ask_the_others_once() -> laravel::Result<()> {
    with_email(async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO, DI]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || {
                join(BO, id, Role::Admin).await;
                join(DI, id, Role::Member).await;
                let (ann, cy) = (asker(ANN).await.by.person, asker(CY).await);
                bans::block(cy, ann, REASON, true).await.unwrap();
                ownership::ask(cy, id, true).await.unwrap();
                ownership::answer(asker(BO).await, id, false).await.unwrap();
                db::table("emails").delete().await.unwrap();
            })
            .await;
            let look = async |app: &Application| app.scope(async || organizations::clean_up().await.unwrap()).await;
            tokio::join!(look(one), look(two));
            look(one).await;
            one.scope(async || {
                assert_eq!(count("emails").await, 1, "round {round}");
                let answer = ownership::answer(asker(DI).await, id, true).await.unwrap();
                assert_eq!(answer, Answered::Accepted, "round {round}");
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}

/// Ann appeals at the moment her organization is deleted. Either it's gone, or it stays until we have answered.
#[tokio::test(flavor = "multi_thread")]
async fn an_appeal_at_the_last_moment_holds_it_or_is_too_late() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        sign_up(one, &[ANN, BO]).await;
        let _cy = staff(one, CY).await;
        for round in 0..ROUNDS {
            let id = one.scope(organize).await;
            one.scope(async || join(BO, id, Role::Member).await).await;
            one.scope(async || an_end_that_is_due(id).await).await;
            let ann = one.scope(async || asker(ANN).await).await;
            let look = one.scope(async || organizations::clean_up().await.unwrap());
            let appeal = two.scope(async || bans::appeal(ann, "It wasn't me").await.unwrap());
            let ((), appealed) = tokio::join!(look, appeal);
            assert_eq!(appealed, bans::Appealed::Done, "round {round}");
            one.scope(async || {
                let is_there = async || organizations::for_staff(id).await.unwrap().is_some();
                let before = is_there().await;
                organizations::clean_up().await.unwrap();
                assert_eq!(is_there().await, before, "round {round}");
                assert_eq!(count("owner_searches").await, u64::from(before), "round {round}");
                db::table("owner_searches").delete().await.unwrap();
                unblock_everyone().await;
            })
            .await;
        }
    })
    .await
}
