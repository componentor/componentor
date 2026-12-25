//! The rules on sessions in record 0003, Decisions 18 to 20, as this app uses them. The attacks on them are
//! tested in `crates/accounts`.

use crate::support::providers::Browser;
use crate::support::stand_in::SETTINGS;
use crate::support::*;
use app::session;
use laravel::config::Env;
use laravel::config::session::Driver;
use laravel::cookie::SameSite;
use laravel::crypt::Cipher;
use laravel::db;
use laravel::http::Request;
use laravel::testing::prelude::*;

fn create() -> Application {
    with_test_routes(app::testing::configure()).create()
}

fn on_the_real_site() -> Application {
    with_test_routes(app::testing::configure().with_env("APP_URL", "https://componentor.com")).create()
}

fn assert_strict(cookie: &str) {
    assert!(cookie.starts_with("__Host-componentor_session="), "{cookie}");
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
    let app = app::configure()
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
    assert_eq!(session.cookie, "__Host-componentor_session");
    assert_eq!((session.path.as_str(), session.domain.as_deref()), ("/", None));
    assert_eq!((session.secure, session.http_only), (Some(true), true));
    assert_eq!(session.same_site, SameSite::Lax);
}

#[laravel::test(app = create)]
async fn the_public_site_has_no_session(app: Application) {
    let ann = sign_in(&app, ANN).await;
    for path in ["/", "/download", "/site.css", "/no-such-page"] {
        let response = app.get(path).with_cookies_from(&ann).await;
        assert_eq!(response.headers().get("set-cookie"), None, "{path}");
        assert_ne!(response.header("cache-control"), Some("no-store"), "{path}");
    }
    assert_eq!(db::table("sessions").count().await.unwrap(), 1);
}

fn behind_a_proxy() -> Application {
    app::testing::configure()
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

// Strangers.

fn with_providers() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

/// Asking for a passkey needs a session, and has a limit for each address. So does going to a provider, but only
/// with a purpose, which the wrong forms lack.
#[laravel::test(app = with_providers)]
async fn no_request_of_a_stranger_leaves_a_session_behind(app: Application) {
    assert_strangers_store_nothing(&app, &[]).await;
}

/// The message comes along in the address, and only those on the list.
#[laravel::test(app = with_providers)]
async fn a_stranger_who_is_too_late_is_told_so(app: Application) {
    for (path, says) in [
        ("/sign-in/new-login/create", "That took too long. Please sign in again."),
        ("/sign-in/second-step", "how you sign in has just changed"),
        ("/sign-in/undo", "Nothing has changed. Please sign in again."),
        ("/sign-in/passkey/answer", "That took too long. Please try again."),
    ] {
        let mut stranger = Browser::new(&app);
        let answer = stranger.post(path, &[]).await;
        answer.assert_status(303);
        stranger.follow(&answer).await.assert_ok().assert_see(says);
        assert_eq!(stranger.cookie, None, "{path}");
    }
    for made_up in ["pay-here", "%3Cb%3E", "Please+pay"] {
        let page = app.get(format!("/sign-in?say={made_up}")).await;
        page.assert_ok()
            .assert_dont_see("class=\"notice")
            .assert_dont_see("pay");
    }
    assert_eq!(db::table("sessions").count().await.unwrap(), 0);
}
