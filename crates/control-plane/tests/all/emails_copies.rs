//! Two copies of the app that send at the same time (record 0001, Decision 76).

use crate::support::mailbox::{self, Mailbox};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::id_of;
use app::audit::{self, Action};
use app::emails::send_due;
use componentor_accounts::testing::copies::with_two_copies;
use laravel::Application;
use laravel::db::{self, col};
use laravel::testing::TestCommandResult;
use laravel::testing::prelude::*;

const ROUNDS: usize = 8;

async fn two(test: impl AsyncFnOnce(&Application, &Application, &Mailbox)) {
    let mailbox = Mailbox::default();
    let copy = || mailbox::configure(&mailbox);
    with_two_copies(copy, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        test(one, two, &mailbox).await;
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn each_email_is_sent_by_one_copy() {
    two(async |one, two, mailbox| {
        let _http = one.scope(async || honest()).await;
        const NAMES: [&str; 6] = ["a", "b", "c", "d", "e", "f"];
        for round in 0..ROUNDS {
            let people = one
                .scope(async || {
                    let mut people = Vec::new();
                    for _ in NAMES {
                        people.push(laravel::str::uuid7());
                    }
                    let now = laravel::now().timestamp();
                    for (person, name) in people.iter().zip(NAMES) {
                        db::table("people")
                            .insert(db::values! {
                                id: *person, name: name, email: format!("{name}{round}@example.com"),
                                created_at: now, last_signed_in_at: now,
                            })
                            .await
                            .unwrap();
                    }
                    people
                })
                .await;
            // Half of them while both are sending.
            let happens = async |app: &Application, some: &[laravel::str::Uuid]| {
                app.scope(async || {
                    for person in some {
                        audit::record_by_app(*person, Action::PasskeyAdded).await.unwrap();
                    }
                })
                .await;
            };
            let send = async || send_due().await.unwrap();
            happens(one, &people[..3]).await;
            tokio::join!(one.scope(send), two.scope(send), happens(two, &people[3..]));
            tokio::join!(one.scope(send), two.scope(send));
            let mut got: Vec<_> = mailbox.take().into_iter().map(|mail| mail.to).collect();
            got.dedup();
            assert_eq!(got.len(), 6, "round {round}: {got:?}");
            assert_eq!(mailbox.tries(), 6, "round {round}");
        }
    })
    .await;
}

/// The account goes while a copy sends an email about it. Nothing of it stays, and the last email comes once.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_goes_meanwhile_leaves_only_its_last_email() {
    two(async |one, two, mailbox| {
        let _http = one.scope(async || honest()).await;
        for round in 0..ROUNDS {
            let mut ann = Browser::new(one);
            ann.ip = [10, 1, u8::try_from(round).unwrap(), 1].into();
            ann.sign_up("google", ANN).await;
            ann.connect("github", Someone { email: ANN.email, ..BO }).await;
            let person = one.scope(async || id_of(ANN.email).await).await;
            let goes = async || {
                db::table("people")
                    .filter(col("id").eq(person))
                    .update(db::values! { delete_at: laravel::now().timestamp() - std::time::Duration::from_secs(1) })
                    .await
                    .unwrap();
                app::leaving::delete_due().await.unwrap();
            };
            let send = async || send_due().await.unwrap();
            tokio::join!(two.scope(send), one.scope(goes));
            tokio::join!(two.scope(send), one.scope(send));
            let mails = mailbox.take();
            let last = mails.iter().filter(|mail| mail.subject.contains("is deleted")).count();
            assert_eq!(last, 1, "round {round}: {mails:?}");
            assert!(mails.len() <= 2, "round {round}: {mails:?}");
            let left = async || {
                db::table("emails")
                    .filter(col("kind").ne("forget"))
                    .count()
                    .await
                    .unwrap()
            };
            assert_eq!(one.scope(left).await, 0, "round {round}");
        }
    })
    .await;
}

/// What the job on the server runs.
async fn once(app: &Application, key: &str) -> TestCommandResult {
    let text = "Two lines.\nHere they are.";
    app.command_args([
        "notice:add",
        "--by",
        "Test",
        "--title",
        key,
        "--text",
        text,
        "--link",
        "/privacy",
        "--once",
        key,
    ])
    .await
}

async fn saved(app: &Application) -> (u64, u64) {
    app.scope(async || {
        let emails = db::table("emails").filter(col("kind").eq("notice"));
        (
            db::table("notices").count().await.unwrap(),
            emails.count().await.unwrap(),
        )
    })
    .await
}

const SENT_NOW: &str = "2 emails are on their way";
const SENT_BEFORE: &str = "went out already";

async fn ann_and_bo(app: &Application) {
    Browser::new(app).sign_up("google", ANN).await;
    Browser::new(app).sign_up("google", BO).await;
}

/// The job can be started again by itself, also while the first one still runs.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_notice_twice_at_once_goes_out_once() {
    two(async |one, two, mailbox| {
        let _http = one.scope(async || honest()).await;
        ann_and_bo(one).await;
        for round in 0..ROUNDS {
            let key = format!("round-{round}");
            let (first, second) = tokio::join!(once(one, &key), once(two, &key));
            first.assert_exit_code(0);
            second.assert_exit_code(0);
            let said = [&first, &second].map(|run| run.error_output().contains(SENT_NOW));
            assert!(said[0] != said[1], "round {round}: {said:?}");
            let late = if said[0] { &second } else { &first };
            late.assert_error_output_contains(SENT_BEFORE);
            let rounds = u64::try_from(round).unwrap() + 1;
            assert_eq!(saved(one).await, (rounds, 2 * rounds), "round {round}");

            let send = async || send_due().await.unwrap();
            tokio::join!(one.scope(send), two.scope(send));
            assert_eq!(mailbox.take().len(), 2, "round {round}");
            assert_eq!(mailbox.tries(), 2, "round {round}");
        }
    })
    .await;
}

/// The command only saves. Whichever copy of the app runs afterwards sends, also one that wasn't there then.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_between_saving_and_sending_loses_and_repeats_nothing() {
    two(async |one, two, mailbox| {
        let _http = one.scope(async || honest()).await;
        ann_and_bo(one).await;
        once(one, "a-restart")
            .await
            .assert_exit_code(0)
            .assert_error_output_contains(SENT_NOW);
        assert_eq!(mailbox.tries(), 0, "the command sends nothing itself");
        // The job runs again before anything is sent, and again after.
        for sent in [2, 0] {
            once(two, "a-restart")
                .await
                .assert_exit_code(0)
                .assert_error_output_contains(SENT_BEFORE);
            two.scope(async || send_due().await.unwrap()).await;
            assert_eq!(mailbox.take().len(), sent);
        }
        assert_eq!(saved(two).await, (1, 2));
    })
    .await;
}
