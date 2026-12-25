//! Attacks on the session, and the rules in record 0003, Decisions 18 to 20.

use crate::support::*;
use componentor_accounts::http::{said, with_session};
use componentor_accounts::session;
use laravel::config::Env;
use laravel::config::session::Driver;
use laravel::cookie::SameSite;
use laravel::crypt::Cipher;
use laravel::db::{self, col, values};
use laravel::http::Request;
use laravel::session::Session;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::ToSpan;
use serde_json::json;

async fn rows() -> i64 {
    i64::try_from(db::table("sessions").count().await.unwrap()).unwrap()
}

// A stolen database.

#[laravel::test(app = create)]
async fn a_stolen_database_holds_no_token_and_no_readable_content(app: Application) -> laravel::Result<()> {
    let ann = sign_in(&app, ANN).await;
    app.post("/t/note").with_cookies_from(&ann).await.assert_ok();
    let token = token(&ann);
    assert_eq!(token.len(), 43);

    let hash: String = db::table("sessions").value("token_hash").await?.unwrap();
    let content: String = db::table("sessions").value("content").await?.unwrap();
    assert_eq!(hash.len(), 64);
    assert_ne!(hash, token);
    assert!(content.starts_with("aes-256-gcm.1:"));
    for secret in [token.as_str(), "kept", "some-provider"] {
        assert!(!content.contains(secret), "{secret}");
    }

    // The hash doesn't work as a token, in the cookie or cut to a token's length.
    for stolen in [hash.as_str(), &hash[..43]] {
        app.get("/t/who").cookie(COOKIE, stolen).await.assert_content("nobody");
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn content_moved_to_another_session_is_refused(app: Application) -> laravel::Result<()> {
    let ann = sign_in(&app, ANN).await;
    let bo = sign_in(&app, BO).await;
    let content: String = db::table("sessions")
        .filter(col("person_id").eq(ANN))
        .value("content")
        .await?
        .unwrap();
    db::table("sessions")
        .filter(col("person_id").eq(BO))
        .update(values! { content: content })
        .await?;

    assert_signed_out(&app, &bo).await;
    assert_signed_in(&app, &ann, ANN).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn a_start_moved_in_the_database_does_not_extend_a_session(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let ann = sign_in(&app, ANN).await;
    app.travel((14 * 24).hours());
    let now = laravel::now().timestamp();
    db::table("sessions")
        .update(values! { started_at: now, last_used_at: now })
        .await?;

    assert_signed_out(&app, &ann).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn content_that_cannot_be_read_ends_the_session(app: Application) -> laravel::Result<()> {
    let ann = sign_in(&app, ANN).await;
    db::table("sessions").update(values! { content: "garbage" }).await?;

    assert_signed_out(&app, &ann).await;
    Ok(())
}

// Tokens.

#[laravel::test(app = create)]
async fn every_renewal_makes_the_old_token_useless(app: Application) {
    let guest = app.post("/t/note").await;
    let mut current = app.post(format!("/t/sign-in/{ANN}")).with_cookies_from(&guest).await;
    assert_ne!(token(&guest), token(&current));
    assert_signed_out(&app, &guest).await;

    for renewal in ["/t/second-step", "/t/methods", &format!("/t/sign-in/{ANN}")] {
        let renewed = app.post(renewal).with_cookies_from(&current).await;
        renewed.assert_ok();
        assert_ne!(token(&current), token(&renewed), "{renewal}");
        assert_signed_out(&app, &current).await;
        assert_signed_in(&app, &renewed, ANN).await;
        app.get("/t/note")
            .with_cookies_from(&renewed)
            .await
            .assert_content("kept");
        current = renewed;
    }
    assert_eq!(rows().await, 1);
}

#[laravel::test(app = create)]
async fn a_token_chosen_by_an_attacker_is_not_used(app: Application) {
    let chosen = "a".repeat(43);
    let response = app.post(format!("/t/sign-in/{ANN}")).cookie(COOKIE, &chosen).await;

    assert_ne!(token(&response), chosen);
    app.get("/t/who").cookie(COOKIE, &chosen).await.assert_content("nobody");

    // Not when the visitor isn't signing in either.
    let response = app.post("/t/note").cookie(COOKIE, &chosen).await;
    assert_ne!(token(&response), chosen);
}

#[laravel::test(app = create)]
async fn a_changed_or_cut_cookie_is_refused(app: Application) {
    let ann = sign_in(&app, ANN).await;
    let sent = sent_cookie(&ann).unwrap();
    let (name, rest) = sent.split_once('=').unwrap();
    let value = rest.split(';').next().unwrap();
    let with = async |value: &str| {
        app.get("/t/who")
            .header("cookie", format!("{name}={value}"))
            .await
            .assert_ok()
            .text()
    };
    assert_eq!(with(value).await, ANN.to_string());

    let mut attacks = vec![String::new(), token(&ann), format!("{value}x")];
    for at in [1, value.len() / 3, value.len() / 2, value.len() - 8] {
        attacks.push(value[..at].to_owned());
        let other = if value.as_bytes()[at] == b'A' { "B" } else { "A" };
        attacks.push(format!("{}{other}{}", &value[..at], &value[at + 1..]));
    }
    for attack in attacks {
        assert_eq!(with(&attack).await, "nobody", "{attack}");
    }
}

#[laravel::test(app = create)]
async fn another_person_in_the_same_browser_gets_nothing_from_the_first(app: Application) {
    let ann = sign_in(&app, ANN).await;
    app.post("/t/note").with_cookies_from(&ann).await.assert_ok();
    let bo = app.post(format!("/t/sign-in/{BO}")).with_cookies_from(&ann).await;

    assert_signed_in(&app, &bo, BO).await;
    app.get("/t/note").with_cookies_from(&bo).await.assert_content("");
    assert_signed_out(&app, &ann).await;
}

#[laravel::test(app = create)]
async fn only_the_browser_that_changes_something_gets_a_new_token(app: Application) {
    let (one, two) = (sign_in(&app, ANN).await, sign_in(&app, ANN).await);
    let new = app.post("/t/methods").with_cookies_from(&one).await;
    assert_ne!(token(&one), token(&new));

    // Every answer to the other one may get lost, because none of them brings anything that it needs.
    for _ in 0..2 {
        let next = app.get("/t/who").with_cookies_from(&two).await;
        next.assert_content(&ANN.to_string());
        assert_eq!(token(&two), token(&next));
    }
}

// Time.

#[laravel::test(app = create)]
async fn a_session_ends_after_24_hours_without_use(app: Application) {
    app.freeze_second();
    let ann = sign_in(&app, ANN).await;
    app.travel((24 * 3600 - 1).seconds());
    assert_signed_in(&app, &ann, ANN).await;
    app.travel((24 * 3600).seconds());

    assert_signed_out(&app, &ann).await;
}

/// A page that is left open asks for what others did, and nobody uses it.
#[laravel::test(app = create)]
async fn what_a_page_asks_by_itself_is_no_use(app: Application) {
    app.freeze_second();
    let ann = sign_in(&app, ANN).await;
    app.travel((24 * 3600 - 1).seconds());
    let asks = app.get("/t/who").header("x-by-itself", "1").with_cookies_from(&ann);
    asks.await.assert_content(&ANN.to_string());
    app.travel(1.seconds());
    assert_signed_out(&app, &ann).await;
}

#[laravel::test(app = create)]
async fn a_session_ends_after_14_days_however_it_is_used_and_renewed(app: Application) {
    app.freeze_second();
    let mut current = sign_in(&app, ANN).await;
    // Used every 12 hours, and renewed in a different way each time.
    for turn in 0..27 {
        app.travel(12.hours());
        let renewal = ["/t/second-step", "/t/methods", "/t/note"][turn % 3];
        let response = app.post(renewal).with_cookies_from(&current).await;
        response.assert_ok();
        assert_signed_in(&app, &response, ANN).await;
        current = response;
    }
    app.travel((12 * 3600 - 1).seconds());
    assert_signed_in(&app, &current, ANN).await;
    app.travel(1.second());

    assert_signed_out(&app, &current).await;
    replay(app.post("/t/second-step"), &current).await.assert_ok();
    assert_signed_out(&app, &current).await;
}

#[laravel::test(app = create)]
async fn code_that_clears_the_session_does_not_make_it_younger(app: Application) {
    app.freeze_second();
    let mut current = sign_in(&app, ANN).await;
    for _ in 0..14 {
        app.travel((24 * 3600 - 1).seconds());
        current = app.post("/t/start-over").with_cookies_from(&current).await;
        assert_signed_in(&app, &current, ANN).await;
    }
    app.travel(14.seconds());
    assert_signed_out(&app, &current).await;
}

#[laravel::test(app = create)]
async fn signing_in_again_starts_the_14_days_again(app: Application) {
    app.freeze_second();
    let mut current = sign_in(&app, ANN).await;
    for _ in 0..13 {
        app.travel(23.hours());
        current = app.post("/t/note").with_cookies_from(&current).await;
    }
    current = app.post(format!("/t/sign-in/{ANN}")).with_cookies_from(&current).await;
    for _ in 0..14 {
        app.travel(23.hours());
        current = app.post("/t/note").with_cookies_from(&current).await;
        assert_signed_in(&app, &current, ANN).await;
    }
}

#[laravel::test(app = create)]
async fn no_cookie_outlives_a_session(app: Application) {
    let ann = sign_in(&app, ANN).await;
    let cookie = sent_cookie(&ann).unwrap();
    assert!(cookie.contains("Max-Age=86400"), "{cookie}");

    // Laravel's own "remember me" cookie of 400 days, whatever code would make it.
    let response = app.get("/t/remember-me").await;
    response.assert_ok();
    assert_eq!(response.headers().get("set-cookie"), None);
}

#[laravel::test(app = create)]
async fn ended_sessions_are_cleaned_up(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    sign_in(&app, ANN).await;
    app.travel(23.hours());
    let bo = sign_in(&app, BO).await;
    app.tick("sessions:clean-up").await?;
    assert_eq!(rows().await, 2);
    app.travel(1.hour());
    app.tick("sessions:clean-up").await?;

    assert_eq!(rows().await, 1);
    assert_signed_in(&app, &bo, BO).await;
    Ok(())
}

// Several requests at once.

/// Starts a slow request, runs `meanwhile` while it holds the old session, and lets it finish.
async fn during(
    app: &Application,
    slow: TestRequest,
    meanwhile: impl Future<Output = TestResponse>,
) -> (TestResponse, TestResponse) {
    let gate = app.resolve::<Gate>().await;
    tokio::join!(slow, async {
        gate.waiting.notified().await;
        let response = meanwhile.await;
        gate.go_on.notify_one();
        response
    })
}

#[laravel::test(app = create)]
async fn a_request_under_way_during_a_renewal_does_not_undo_it(app: Application) {
    let old = sign_in(&app, ANN).await;
    let (slow, renewed) = during(&app, app.get("/t/slow").with_cookies_from(&old), async {
        app.post("/t/second-step").with_cookies_from(&old).await
    })
    .await;

    // It was allowed when it started, so it's answered. But it must not send the old token back.
    slow.assert_ok().assert_content(&ANN.to_string());
    assert_eq!(sent_cookie(&slow), None);
    assert_signed_out(&app, &old).await;
    assert_signed_in(&app, &renewed, ANN).await;
    assert_eq!(rows().await, 1);
}

#[laravel::test(app = create)]
async fn a_request_that_changes_nothing_does_not_put_back_what_it_read(app: Application) {
    let ann = sign_in(&app, ANN).await;
    during(&app, app.get("/t/slow").with_cookies_from(&ann), async {
        app.post("/t/note").with_cookies_from(&ann).await
    })
    .await;
    app.get("/t/note").with_cookies_from(&ann).await.assert_content("kept");
}

#[laravel::test(app = create)]
async fn two_renewals_at_once_leave_one_token(app: Application) {
    let old = sign_in(&app, ANN).await;
    let (second, first) = during(&app, app.post("/t/slow-renewal").with_cookies_from(&old), async {
        app.post("/t/second-step").with_cookies_from(&old).await
    })
    .await;

    assert_eq!(sent_cookie(&second), None);
    assert_signed_out(&app, &old).await;
    assert_signed_in(&app, &first, ANN).await;
    assert_eq!(rows().await, 1);
}

#[laravel::test(app = create)]
async fn a_request_with_the_old_token_right_after_a_renewal_keeps_the_new_cookie(app: Application) {
    let old = sign_in(&app, ANN).await;
    app.post("/t/second-step").with_cookies_from(&old).await.assert_ok();

    let late = app.get("/t/who").with_cookies_from(&old).await;
    late.assert_content("nobody");
    assert_eq!(sent_cookie(&late), None);
}

#[laravel::test(app = create)]
async fn signing_out_everywhere_beats_a_renewal_under_way(app: Application) {
    let (one, two) = (sign_in(&app, ANN).await, sign_in(&app, ANN).await);
    let (renewal, _) = during(&app, app.post("/t/slow-renewal").with_cookies_from(&one), async {
        app.post("/t/sign-out-everywhere").with_cookies_from(&two).await
    })
    .await;

    assert_eq!(sent_cookie(&renewal), None);
    assert_eq!(rows().await, 0);
}

// Lists and signing out.

#[laravel::test(app = create)]
async fn a_person_sees_only_their_own_live_sessions(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    sign_in(&app, ANN).await;
    app.travel(24.hours());
    sign_in(&app, BO).await;
    app.post(format!("/t/sign-in/{ANN}"))
        .header(
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0",
        )
        .await
        .assert_ok();
    app.travel(1.second());
    let this = sign_in(&app, ANN).await;

    app.get("/t/active")
        .with_cookies_from(&this)
        .await
        .assert_exact_json(json!([
            ["other", "other", "some-provider", true],
            ["firefox", "linux", "some-provider", false],
        ]));
    app.get("/t/active").await.assert_exact_json(json!([]));
    Ok(())
}

#[laravel::test(app = create)]
async fn one_session_can_be_ended_but_not_another_persons(app: Application) -> laravel::Result<()> {
    let (ann, bo) = (sign_in(&app, ANN).await, sign_in(&app, BO).await);
    let id: Uuid = db::table("sessions")
        .filter(col("person_id").eq(ANN))
        .value("id")
        .await?
        .unwrap();
    assert_eq!(id.get_version_num(), 7);

    app.scope(async || session::end(BO, id).await).await?;
    assert_signed_in(&app, &ann, ANN).await;
    app.scope(async || session::end(ANN, id).await).await?;
    assert_signed_out(&app, &ann).await;
    assert_signed_in(&app, &bo, BO).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn signing_out_removes_the_session_and_the_cookie(app: Application) {
    let ann = sign_in(&app, ANN).await;
    let out = app.post("/t/sign-out").with_cookies_from(&ann).await;

    out.assert_cookie_expired(COOKIE);
    assert_signed_out(&app, &ann).await;
    assert_eq!(rows().await, 0);
}

#[laravel::test(app = create)]
async fn signing_out_everywhere_ends_every_session_of_one_person(app: Application) {
    let (one, two, bo) = (
        sign_in(&app, ANN).await,
        sign_in(&app, ANN).await,
        sign_in(&app, BO).await,
    );
    let out = app.post("/t/sign-out-everywhere").with_cookies_from(&one).await;

    out.assert_cookie_expired(COOKIE);
    assert_signed_out(&app, &one).await;
    assert_signed_out(&app, &two).await;
    assert_signed_in(&app, &bo, BO).await;
}

// Cookies, forged requests and pages.

#[laravel::test(app = create)]
async fn visitors_without_anything_to_remember_get_no_cookie_and_no_row(app: Application) {
    let response = app.get("/t/empty").await;

    response.assert_ok();
    assert_eq!(response.headers().get("set-cookie"), None);
    assert_eq!(rows().await, 0);
}

fn on_the_real_site() -> Application {
    configure().with_env("APP_URL", "https://example.com").create()
}

fn assert_strict(cookie: &str) {
    assert!(cookie.starts_with("__Host-tests_session="), "{cookie}");
    for attribute in [
        "; Secure",
        "; HttpOnly",
        "; SameSite=Lax",
        "; Path=/",
        "; Max-Age=86400",
    ] {
        assert!(cookie.contains(attribute), "{cookie}");
    }
    assert!(!cookie.contains("Domain"), "{cookie}");
}

#[laravel::test(app = on_the_real_site)]
async fn the_cookie_is_strict(app: Application) {
    let ann = sign_in(&app, ANN).await;
    assert_strict(&sent_cookie(&ann).unwrap());
    assert_eq!(ann.headers().get_all("set-cookie").iter().count(), 1);

    // A browser ignores a removal without the same attributes.
    let out = app.post("/t/sign-out").with_cookies_from(&ann).await;
    let removal = sent_cookie(&out).unwrap();
    for attribute in ["; Secure", "; Path=/", "; Max-Age=0"] {
        assert!(removal.contains(attribute), "{removal}");
    }
}

/// Even when someone forgets the `https` in `APP_URL`, or tries to loosen the rules.
#[test]
fn settings_cannot_loosen_the_rules() {
    let app = plain()
        .replace_env(Env::from_iter([
            ("APP_ENV", "production"),
            ("APP_URL", "http://localhost"),
            ("APP_CIPHER", "aes-256-cbc"),
            ("SESSION_DRIVER", "memory"),
            ("SESSION_LIFETIME", "576000"),
            ("SESSION_ENCRYPT", "false"),
            ("SESSION_COOKIE", "mine"),
            ("SESSION_PATH", "/account"),
            ("SESSION_DOMAIN", "example.com"),
            ("SESSION_SECURE_COOKIE", "false"),
            ("SESSION_HTTP_ONLY", "false"),
            ("SESSION_SAME_SITE", "none"),
        ]))
        .create();
    let config = app.config();
    let session = &config.session;

    assert_eq!(config.app.cipher, Cipher::Aes256Gcm);
    assert_eq!(session.driver, Driver::Custom("hashed".to_owned()));
    assert_eq!(*session.lifetime, session::UNUSED_FOR);
    assert_eq!(session.cookie, "__Host-tests_session");
    assert_eq!((session.path.as_str(), session.domain.as_deref()), ("/", None));
    assert_eq!((session.secure, session.http_only), (Some(true), true));
    assert_eq!(session.same_site, SameSite::Lax);
}

#[laravel::test(app = create)]
async fn changes_must_come_from_our_own_pages(app: Application) {
    let ann = sign_in(&app, ANN).await;
    for origin in ["cross-site", "same-site", "none", ""] {
        app.post("/t/sign-out-everywhere")
            .with_cookies_from(&ann)
            .header("sec-fetch-site", origin)
            .await
            .assert_forbidden();
    }
    assert_signed_in(&app, &ann, ANN).await;
}

#[laravel::test(app = create)]
async fn pages_with_a_session_are_never_cached_or_framed(app: Application) {
    let page = app.get("/t/who").await;
    page.assert_header("cache-control", "no-store");
    page.assert_header("x-frame-options", "DENY");
    let policy = page.headers()["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("default-src 'self'") && policy.contains("frame-ancestors 'none'"));
}

// Messages for the next page.

fn with_messages() -> Application {
    configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.prefix("/m").middleware(with_session()).group(|route| {
                    route.post("/say", |session: Session| async move {
                        session.put(session::NOTICE, "hello")
                    });
                    route.post(
                        "/flash",
                        |session: Session| async move { session.flash("errors", "typed") },
                    );
                    route.get("/hear", |session: Session| async move {
                        session.pull::<String>(session::NOTICE).unwrap_or_default()
                    });
                    route.get("/address", |request: Request| async move {
                        said(&request, &["one", "two"]).unwrap_or("nothing")
                    });
                });
            });
        })
        .create()
}

/// Otherwise anyone could fill the table, one request at a time.
#[laravel::test(app = with_messages)]
async fn a_message_alone_starts_no_session(app: Application) {
    for path in ["/m/say", "/m/flash"] {
        let answer = app.post(path).await;
        answer.assert_ok();
        assert_eq!(sent_cookie(&answer), None, "{path}");
    }
    // Also with a cookie that was never one.
    let made_up = format!("{COOKIE}={}", "a".repeat(43));
    app.post("/m/say").header("cookie", &made_up).await.assert_ok();
    assert_eq!(rows().await, 0);

    // Whoever has a session hears it on the next page, once.
    let ann = sign_in(&app, ANN).await;
    app.post("/m/say").with_cookies_from(&ann).await.assert_ok();
    for expected in ["hello", ""] {
        let page = app.get("/m/hear").with_cookies_from(&ann).await;
        page.assert_content(expected);
    }
    assert_eq!(rows().await, 1);
}

#[laravel::test(app = with_messages)]
async fn a_page_says_only_what_is_on_its_own_list(app: Application) {
    for (query, expected) in [
        ("", "nothing"),
        ("?say=one", "one"),
        ("?next=/a&say=two", "two"),
        ("?say=three", "nothing"),
        ("?say=", "nothing"),
        ("?say=%6Fne", "nothing"),
        ("?say=%3Cb%3E", "nothing"),
        ("?says=one", "nothing"),
    ] {
        let page = app.get(format!("/m/address{query}")).await;
        page.assert_content(expected);
    }
}

// Visitor addresses.

fn behind_a_proxy() -> Application {
    configure()
        .with_env("TRUSTED_PROXIES", "10.0.0.0/8,192.0.2.1")
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/ip", |request: Request| async move { request.ip().to_string() });
            });
        })
        .create()
}

#[laravel::test(app = behind_a_proxy)]
async fn only_our_own_proxy_can_say_who_the_visitor_is(app: Application) {
    let from = async |peer: &str| {
        app.get("/ip")
            .with_ip(peer.parse::<std::net::IpAddr>().unwrap())
            .header("x-forwarded-for", "203.0.113.7")
            .await
            .text()
    };
    assert_eq!(from("10.1.2.3").await, "203.0.113.7");
    assert_eq!(from("198.51.100.9").await, "198.51.100.9");
}
