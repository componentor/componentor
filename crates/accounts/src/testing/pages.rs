//! Small pages with a session, for tests of the session itself, and what the tests ask about them.

use laravel::foundation::ApplicationBuilder;
use laravel::http::{Json, Response};
use laravel::prelude::*;
use laravel::session::Session;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::json;
use tokio::sync::Notify;

use crate::http::with_session;
use crate::session::{self, Active, Proof};

pub const ANN: Uuid = Uuid::from_u128(0x0197_0000_0000_7000_8000_0000_0000_0001);
pub const BO: Uuid = Uuid::from_u128(0x0197_0000_0000_7000_8000_0000_0000_0002);

/// What the test routes answer with.
pub trait AssertContent {
    fn assert_content(&self, expected: &str) -> &Self;
}

impl AssertContent for TestResponse {
    #[track_caller]
    fn assert_content(&self, expected: &str) -> &Self {
        assert_eq!(self.text(), expected);
        self
    }
}

/// Holds a request to `/slow` or `/slow-renewal` after it has read its session.
#[derive(Default, Debug)]
pub struct Gate {
    pub waiting: Notify,
    pub go_on: Notify,
}

pub fn with_test_routes(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_services(|app| {
        app.instance(Gate::default());
    })
    .with_routing(|routing, _| {
        routing.web(|route| {
            route.prefix("/t").middleware(with_session()).group(test_routes);
        });
    })
}

fn test_routes(route: &mut Router) {
    route.get("/who", |session: Session| async move { who(&session) });
    route.get("/empty", || async { "nothing" });
    route.post("/note", |session: Session| async move {
        session.put("note", "kept");
        "noted"
    });
    route.get("/note", |session: Session| async move {
        session.get::<String>("note").unwrap_or_default()
    });
    route.post(
        "/sign-in/{person}",
        |Params(person): Params<Uuid>, session: Session| async move {
            session::signed_in(&session, person, 0, "some-provider", Proof::Login).await?;
            Ok::<_, laravel::Error>(who(&session))
        },
    );
    route.post(
        "/sign-in/{person}/{round}",
        |Params((person, round)): Params<(Uuid, i64)>, session: Session| async move {
            session::signed_in(&session, person, round, "some-provider", Proof::Login).await
        },
    );
    route.post("/second-step", |session: Session| async move {
        session::proved_again(&session, Proof::Strong)
    });
    route.post("/methods", |session: Session| async move {
        session::sign_in_methods_changed(&session)
    });
    route.post(
        "/sign-out",
        |session: Session| async move { session::sign_out(&session) },
    );
    route.post("/sign-out-everywhere", |session: Session| async move {
        session::sign_out_everywhere(&session).await
    });
    route.get("/active", |session: Session| async move {
        let active: Vec<Active> = session::active(&session).await?;
        Ok::<_, laravel::Error>(Json(json!(
            active
                .iter()
                .map(|one| json!([one.browser, one.system, one.signed_in_with, one.is_this_one]))
                .collect::<Vec<_>>()
        )))
    });
    // What careless code could do: sign in without `signed_in`.
    route.post("/start-over", |session: Session| async move {
        session.invalidate()?;
        session.put("_person", ANN);
        session.regenerate()
    });
    route.get("/slow", |session: Session| async move {
        wait().await?;
        Ok::<_, laravel::Error>(who(&session))
    });
    route.post("/slow-renewal", |session: Session| async move {
        wait().await?;
        session::proved_again(&session, Proof::Strong)
    });
    route.get("/remember-me", || async {
        let cookie = laravel::cookie::Cookie::new("remember_web", "x").forever();
        Response::new("hi").with_cookie(cookie)
    });
}

async fn wait() -> laravel::Result<()> {
    let gate = laravel::resolve::<Gate>().await?;
    gate.waiting.notify_one();
    gate.go_on.notified().await;
    Ok(())
}

fn who(session: &Session) -> String {
    session::person(session).map_or_else(|| "nobody".to_owned(), |person| person.to_string())
}

/// The address of every route there is, with an ID wherever it takes one.
pub fn every_path(app: &Application) -> Vec<String> {
    let filled = |uri: &str| {
        let parts = uri.trim_start_matches('/').split('/');
        let parts: Vec<_> = parts
            .map(|part| {
                if part.starts_with('{') {
                    ANN.to_string()
                } else {
                    part.to_owned()
                }
            })
            .collect();
        format!("/{}", parts.join("/"))
    };
    app.routes().iter().map(|route| filled(&route.uri)).collect()
}

/// Send every request there is as a stranger, with forms that are empty, wrong and made up, and check that none of
/// them leaves a session behind. A new route is tried without anyone thinking of it. `may` has the addresses that
/// need a session to work at all.
pub async fn assert_strangers_store_nothing(app: &Application, may: &[&str]) {
    let wrong = [
        "for",
        "next",
        "code",
        "email",
        "name",
        "reply",
        "terms",
        "delete_empty",
        "at_once",
        "say",
    ];
    let (wrong, empty) = (wrong.map(|field| (field, "x")), [("x", "")]);
    let mut tried = 0_u32;
    for path in every_path(app) {
        if may.contains(&path.as_str()) {
            continue;
        }
        for form in [None, Some(&empty[..]), Some(&wrong[..])] {
            let request = match form {
                None => app.get(&path),
                Some(form) => app.post(&path).form(form),
            };
            // Each from an address of its own, or the limits would stop them.
            tried += 1;
            let answer = request.with_ip(std::net::Ipv4Addr::from(0x0A00_0000 + tried)).await;
            assert!(answer.status().as_u16() < 500, "{path}: {}", answer.status());
            assert_eq!(sent_cookie(&answer), None, "{path} {form:?}");
            let stored = laravel::db::table("sessions").count().await.unwrap();
            assert_eq!(stored, 0, "{path} {form:?}");
        }
    }
    assert!(tried > 100, "only {tried} requests, so the test proves little");
}

pub async fn sign_in(app: &Application, person: Uuid) -> TestResponse {
    let response = app.post(format!("/t/sign-in/{person}")).await;
    response.assert_ok();
    response
}

/// Sends the session cookie as it was, however old it is. `with_cookies_from` leaves out a cookie
/// that has expired, as a browser does, but an attacker doesn't.
pub fn replay(request: TestRequest, with: &TestResponse) -> TestRequest {
    match sent_cookie(with) {
        Some(cookie) => request.header("cookie", cookie.split(';').next().unwrap_or_default()),
        None => request,
    }
}

pub async fn assert_signed_in(app: &Application, with: &TestResponse, person: Uuid) {
    replay(app.get("/t/who"), with)
        .await
        .assert_ok()
        .assert_content(&person.to_string());
}

pub async fn assert_signed_out(app: &Application, with: &TestResponse) {
    replay(app.get("/t/who"), with)
        .await
        .assert_ok()
        .assert_content("nobody");
}

pub fn token(response: &TestResponse) -> String {
    let sent = sent_cookie(response).expect("the response sets the session cookie");
    let (name, _) = sent.split_once('=').expect("a cookie has a name");
    response.cookie(name).expect("the cookie can be read")
}

/// The `Set-Cookie` header of the session, as a browser gets it, in any app: every name ends the same way.
pub fn sent_cookie(response: &TestResponse) -> Option<String> {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap().to_owned())
        .find(|value| value.split('=').next().is_some_and(|name| name.ends_with("_session")))
}
