//! The whole way over real connections, with the stand-in providers that the browser tests use too.

use std::time::{Duration, Instant};

use crate::support::providers::{ANN, Browser, Trip};
use crate::support::stand_in::{Mood, SETTINGS, StandIn};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

fn create(stand_in: StandIn) -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_providers(move |providers| {
            providers.add(stand_in);
        })
        .create()
}

/// Say who you are at the stand-in, and take its reply back.
async fn arrive(browser: &mut Browser<'_>, base: &str, trip: &Trip) -> TestResponse {
    let mut approve = url::Url::parse(&format!("{base}/{}/approve", trip.provider)).unwrap();
    approve.query_pairs_mut().extend_pairs(&trip.query).extend_pairs([
        ("name", ANN.name),
        ("email", ANN.email),
        ("verified", "yes"),
    ]);
    let no_redirects = laravel::http::client::Client::for_provider();
    let answer = no_redirects.get(approve.as_str()).send().await.unwrap();
    let back = url::Url::parse(answer.header("location").unwrap()).unwrap();
    browser.arrive(trip.provider, back.query().unwrap()).await
}

#[tokio::test]
async fn both_providers_work_over_real_connections() {
    let stand_in = StandIn::start(0);
    let base = stand_in.base().to_owned();
    let app = create(stand_in);
    app.scope(async || {
        let mut browser = Browser::new(&app);
        let trip = browser.leave("google", "sign-in").await;
        arrive(&mut browser, &base, &trip)
            .await
            .assert_redirect_to("/sign-in/new-login");
        browser.create().await.assert_redirect_to("/account");
        let trip = browser.leave("github", "connect").await;
        arrive(&mut browser, &base, &trip)
            .await
            .assert_redirect_to("/account/security");

        let mut later = Browser::new(&app);
        let trip = later.leave("github", "sign-in").await;
        arrive(&mut later, &base, &trip).await.assert_redirect_to("/account");
        assert_eq!(later.who().await.as_deref(), Some(ANN.email));
    })
    .await;
}

#[tokio::test]
async fn a_provider_that_is_down_slow_or_confused_holds_nobody_up_for_long() {
    let (down, slow, confused) = (StandIn::down(), StandIn::start(0), StandIn::start(0));
    slow.become_(Mood::Slow);
    confused.become_(Mood::Nonsense);
    // The app waits 10 seconds for a provider, and the slow one answers after 60. So the first two are done before the app
    // would have given up, and the last one because it did, also on a computer that is busy.
    for (stand_in, at_most) in [(down, 10), (confused, 10), (slow, 30)] {
        let mood = format!("{stand_in:?}");
        let app = create(stand_in);
        app.scope(async || {
            let try_it = async |provider: &'static str| {
                let mut browser = Browser::new(&app);
                let trip = browser.leave(provider, "sign-in").await;
                let query = format!("code=a&state={}", trip.get("state"));
                let since = Instant::now();
                browser.arrive(provider, &query).await.assert_redirect_to("/account");
                assert!(since.elapsed() < Duration::from_secs(at_most), "{provider}: {mood}");
                let page = browser.get("/sign-in").await;
                page.assert_see("Please try again in a moment.");
                assert_eq!(browser.who().await, None);
            };
            // Both at once, because the slow one takes as long as the app waits.
            tokio::join!(try_it("google"), try_it("github"));
        })
        .await;
    }
}

#[test]
#[should_panic(expected = "the stand-ins are only for tests")]
fn the_stand_ins_refuse_to_work_in_production() {
    app::configure()
        .replace_env([("APP_ENV", "production")].into_iter().chain(SETTINGS).collect())
        .with_providers(|providers| {
            providers.add(StandIn::down());
        })
        .create();
}
