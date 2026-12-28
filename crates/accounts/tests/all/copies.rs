//! Two copies of the app on one database (record 0001, Decision 76). Unlike the other tests, these
//! commit what they write and use many connections, so requests really do run at the same time.

use std::future::poll_fn;
use std::task::Poll;

use crate::support::*;
use componentor_accounts::session;
use componentor_accounts::testing::copies;
use laravel::Application;
use laravel::db::{self, values};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

/// Two copies with the test routes.
async fn with_two_copies(test: impl AsyncFnOnce(&Application, &Application)) -> laravel::Result<()> {
    copies::with_two_copies(plain, env!("CARGO_MANIFEST_DIR"), test).await
}

async fn rows(app: &Application) -> u64 {
    app.scope(async || db::table("sessions").count().await).await.unwrap()
}

#[tokio::test]
async fn signing_out_through_one_copy_is_known_to_the_other() -> laravel::Result<()> {
    with_two_copies(async |one, two| {
        let ann = sign_in(one, ANN).await;
        assert_signed_in(two, &ann, ANN).await;
        one.post("/t/sign-out").with_cookies_from(&ann).await.assert_ok();
        assert_signed_out(two, &ann).await;

        // As a ban will do: from outside the person's own session.
        let (ann, bo) = (sign_in(one, ANN).await, sign_in(two, BO).await);
        assert_signed_in(one, &ann, ANN).await;
        two.scope(async || session::end_all(ANN).await).await.unwrap();
        assert_signed_out(one, &ann).await;
        assert_signed_in(one, &bo, BO).await;

        // And a new token from one copy is good for the other, where the old one isn't any more.
        let renewed = one.post("/t/methods").with_cookies_from(&bo).await;
        assert_ne!(token(&bo), token(&renewed));
        assert_signed_out(two, &bo).await;
        assert_signed_in(two, &renewed, BO).await;
    })
    .await
}

/// When the only session was last used, as it's written down.
async fn last_used(app: &Application) -> Timestamp {
    let at = app.scope(async || db::table("sessions").value("last_used_at").await);
    at.await.unwrap().unwrap()
}

/// Wait until that is `at`.
async fn until_last_used(app: &Application, at: Timestamp) {
    let written = async {
        while last_used(app).await != at {
            tokio::task::yield_now().await;
        }
    };
    let soon = std::time::Duration::from_secs(20);
    tokio::time::timeout(soon, written)
        .await
        .expect("the last use is written");
}

/// When a session was used is written down after the answer, and that waits while somebody else writes, such as a new
/// version that changes the database.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_was_just_used_goes_on_before_that_is_written() -> laravel::Result<()> {
    with_two_copies(async |one, two| {
        one.freeze_second();
        let ann = sign_in(one, ANN).await;
        let began = last_used(one).await;
        one.travel((24 * 3600 - 1).seconds());
        let mut cleaning = Box::pin(one.scope(session::clean_up));
        let written = two.scope(async || {
            db::transaction(async |_| {
                db::table("sessions").update(values! { system: "other" }).await?;
                assert_signed_in(one, &ann, ANN).await;
                one.travel(1.second());
                assert_signed_in(one, &ann, ANN).await;
                // It has chosen what to delete, and waits as well.
                assert!(poll_fn(|cx| Poll::Ready(cleaning.as_mut().poll(cx).is_pending())).await);
                assert_eq!(last_used(one).await, began, "it isn't written yet");
                Ok(())
            })
            .await
        });
        written.await.unwrap();
        cleaning.await.unwrap();
        until_last_used(one, began + 24.hours()).await;
        one.travel((24 * 3600 - 1).seconds());
        // Looking counts as no use.
        let looks = replay(one.get("/t/who").header("x-by-itself", "1"), &ann);
        looks.await.assert_content(&ANN.to_string());
        one.travel(1.second());
        assert_signed_out(one, &ann).await;
    })
    .await
}

/// The first use since the last note waits to be written, and the session is used again meanwhile. The later one counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_use_while_an_earlier_one_waits_to_be_written_is_not_forgotten() -> laravel::Result<()> {
    with_two_copies(async |one, two| {
        one.freeze_second();
        let ann = sign_in(one, ANN).await;
        let began = last_used(one).await;
        let written = two.scope(async || {
            db::transaction(async |_| {
                db::table("sessions").update(values! { system: "other" }).await?;
                one.travel(23.hours());
                assert_signed_in(one, &ann, ANN).await;
                one.travel(23.hours());
                assert_signed_in(one, &ann, ANN).await;
                // It counts from when it was used, and not from when that is written.
                one.travel(1.hour());
                assert_eq!(last_used(one).await, began, "it isn't written yet");
                // The list of browsers knows it too. Looking counts as no use.
                let active = replay(one.get("/t/active").header("x-by-itself", "1"), &ann).await;
                assert_eq!(active.json().as_array().unwrap().len(), 1);
                Ok(())
            })
            .await
        });
        written.await.unwrap();
        until_last_used(one, began + 46.hours()).await;
        one.travel((23 * 3600 - 1).seconds());
        assert_signed_in(one, &ann, ANN).await;
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn renewals_at_the_same_moment_leave_one_token() -> laravel::Result<()> {
    with_two_copies(async |one, two| {
        for _ in 0..20 {
            let old = sign_in(one, ANN).await;
            let answers = tokio::join!(
                one.post("/t/second-step").with_cookies_from(&old),
                two.post("/t/second-step").with_cookies_from(&old),
                one.post("/t/methods").with_cookies_from(&old),
                two.get("/t/who").with_cookies_from(&old),
            );
            let answers = [answers.0, answers.1, answers.2, answers.3];

            assert_signed_out(two, &old).await;
            let mut good = 0;
            for answer in answers.iter().filter(|answer| sent_cookie(answer).is_some()) {
                answer.assert_ok();
                if token(answer) != token(&old) {
                    assert_signed_in(one, answer, ANN).await;
                    good += 1;
                }
            }
            assert_eq!((good, rows(one).await), (1, 1));
            one.scope(async || session::end_all(ANN).await).await.unwrap();
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn no_session_survives_signing_out_everywhere_at_the_same_moment() -> laravel::Result<()> {
    with_two_copies(async |one, two| {
        for _ in 0..20 {
            let (first, second) = (sign_in(one, ANN).await, sign_in(two, ANN).await);
            let answers = tokio::join!(
                one.post("/t/second-step").with_cookies_from(&first),
                two.get("/t/who").with_cookies_from(&first),
                two.post("/t/sign-out-everywhere").with_cookies_from(&second),
            );

            for answer in [&answers.0, &answers.1, &answers.2, &first, &second] {
                assert_signed_out(one, answer).await;
            }
            assert_eq!(rows(two).await, 0);
        }
    })
    .await
}
