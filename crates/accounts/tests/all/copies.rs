//! Two copies of the app on one database (record 0001, Decision 76). Unlike the other tests, these
//! commit what they write and use many connections, so requests really do run at the same time.

use crate::support::*;
use componentor_accounts::session;
use componentor_accounts::testing::copies;
use laravel::Application;
use laravel::db;
use laravel::testing::prelude::*;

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
