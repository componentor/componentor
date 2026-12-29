//! Stand-ins for Google, GitHub and Apple, because the real ones can't be part of an automatic test: a small
//! server with their addresses, where anyone can say who they are.
//!
//! It lives here, outside the app, and nothing in `src/` knows about it. So no setting can turn it on:
//! the program we ship doesn't contain it.
#![allow(dead_code, reason = "each user of this file needs its own part")]

#[path = "apple_keys.rs"]
pub mod apple_keys;

use std::collections::{HashMap, HashSet};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app::sign_in::{GitHubDriver, apple};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::auth::social::{Driver, Email, Error, Profile, Tokens};
use laravel::axum::extract::{Path, RawQuery, State};
use laravel::axum::response::{Html, IntoResponse, Redirect, Response};
use laravel::axum::routing::{get, post};
use laravel::axum::{self, Router};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const CLIENT_ID: &str = "stand-in-id";
pub const CLIENT_SECRET: &str = "stand-in-secret";

/// The settings that turn Google and GitHub on. For Apple there is [`apple_keys::settings`].
pub const SETTINGS: [(&str, &str); 4] = [
    ("GOOGLE_CLIENT_ID", CLIENT_ID),
    ("GOOGLE_CLIENT_SECRET", CLIENT_SECRET),
    ("GITHUB_CLIENT_ID", CLIENT_ID),
    ("GITHUB_CLIENT_SECRET", CLIENT_SECRET),
];

/// How the server answers when the app exchanges a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Normal,
    Slow,
    Nonsense,
}

/// The query a sign-in started with, and who signed in. A code or a token opens it.
type Grant = HashMap<String, String>;

#[derive(Debug)]
struct Shared {
    mood: Mutex<Mood>,
    grants: Mutex<HashMap<String, Grant>>,
    /// The addresses of those whose name Apple has given. It does that once.
    named: Mutex<HashSet<String>>,
}

/// Points Laravel's social login to the server instead of to the real Google and GitHub. Everything
/// else in the app is as in production.
#[derive(Debug, Clone)]
pub struct StandIn {
    base: String,
    shared: Arc<Shared>,
}

impl StandIn {
    /// Starts the server on a thread of its own. It runs until the program ends.
    pub fn start(port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the port is free");
        listener.set_nonblocking(true).unwrap();
        let shared = Arc::new(Shared {
            mood: Mutex::new(Mood::Normal),
            grants: Mutex::default(),
            named: Mutex::default(),
        });
        let stand_in = Self {
            base: format!("http://{}", listener.local_addr().unwrap()),
            shared: shared.clone(),
        };
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                    axum::serve(listener, routes().with_state(shared)).await.unwrap();
                });
        });
        stand_in
    }

    /// Where nobody listens, like a provider that is down.
    pub fn down() -> Self {
        // Not one that was free a moment ago: another test could have it now. No ordinary program can take this one.
        Self {
            base: "http://127.0.0.1:1".to_owned(),
            shared: Arc::new(Shared {
                mood: Mutex::new(Mood::Normal),
                grants: Mutex::default(),
                named: Mutex::default(),
            }),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn become_(&self, mood: Mood) {
        *self.shared.mood.lock().unwrap() = mood;
    }
}

impl ServiceProvider for StandIn {
    fn register(&self, app: &mut Registrar) {
        assert!(
            !app.config().app.env.is_production(),
            "the stand-ins are only for tests"
        );
        let (google, github) = (self.base.clone(), self.base.clone());
        app.instance(apple::Addresses::at(&format!("{}/apple", self.base)));
        app.social().extend("google", |_| Google(google));
        // The app's own, with other addresses.
        app.social().extend("github", move |_| GitHubDriver {
            authorize_url: format!("{github}/github/authorize"),
            token_url: format!("{github}/github/token"),
            api_url: format!("{github}/github"),
        });
    }
}

fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/{provider}/authorize", get(choose))
        .route("/{provider}/approve", get(approve))
        .route("/{provider}/token", post(token))
        .route("/apple/revoke", post(apple_revoke))
        .route("/apple/keys", get(async || axum::Json(apple_keys::public())))
        .route("/apple/notice", get(apple_notice))
        .route("/github/user", get(github_user))
        .route("/github/user/emails", get(github_emails))
}

fn pairs(query: Option<&str>) -> Grant {
    url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}

/// The page where a real provider asks for a password. This one believes everything.
async fn choose(Path(provider): Path<String>, RawQuery(query): RawQuery) -> Html<String> {
    let hidden: String = pairs(query.as_deref())
        .iter()
        .map(|(name, value)| {
            format!(
                r#"<input type="hidden" name="{}" value="{}">"#,
                escape(name),
                escape(value)
            )
        })
        .collect();
    Html(format!(
        r#"<!doctype html><html lang="en"><title>Stand-in for {provider}</title><h1>Stand-in for {provider}</h1>
<p>Only for tests. Say who you are.</p>
<form action="approve">{hidden}
<p><label>Name <input name="name" value="Ann Example"></label></p>
<p><label>Email address <input name="email" value="ann@example.com"></label></p>
<p><label><input type="checkbox" name="verified" value="yes" checked> Verified</label></p>{hide}
<button name="answer" value="yes">Continue</button> <button name="answer" value="no">Cancel</button></form></html>"#,
        provider = escape(&provider),
        hide = if provider == "apple" {
            "\n<p><label><input type=\"checkbox\" name=\"hide\" value=\"yes\"> Hide my address</label></p>"
        } else {
            ""
        },
    ))
}

async fn approve(
    State(shared): State<Arc<Shared>>,
    Path(provider): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let grant = pairs(query.as_deref());
    if provider == "apple" {
        return apple_back(&shared, grant).into_response();
    }
    let mut back = url::Url::parse(&grant["redirect_uri"]).unwrap();
    back.query_pairs_mut().append_pair("state", &grant["state"]);
    if grant.get("answer").is_some_and(|answer| answer == "no") {
        back.query_pairs_mut().append_pair("error", "access_denied");
        return Redirect::to(back.as_str()).into_response();
    }
    let code = laravel::str::random(40);
    back.query_pairs_mut().append_pair("code", &code);
    shared.grants.lock().unwrap().insert(code, grant);
    Redirect::to(back.as_str()).into_response()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

/// Apple comes back with a form that sends itself. Without scripts there's a button.
fn apple_back(shared: &Shared, grant: Grant) -> Html<String> {
    assert_eq!(grant["response_mode"], "form_post");
    let mut fields = vec![("state", grant["state"].clone())];
    if grant.get("answer").is_some_and(|answer| answer == "no") {
        fields.push(("error", "user_cancelled_authorize".to_owned()));
    } else {
        let code = laravel::str::random(40);
        fields.push(("code", code.clone()));
        if shared.named.lock().unwrap().insert(grant["email"].clone()) {
            let (first, last) = grant["name"].split_once(' ').unwrap_or((&grant["name"], ""));
            let user = json!({ "name": { "firstName": first, "lastName": last }, "email": apple_address(&grant) });
            fields.push(("user", user.to_string()));
        }
        shared.grants.lock().unwrap().insert(code, grant.clone());
    }
    let hidden: String = fields
        .iter()
        .map(|(name, value)| format!(r#"<input type="hidden" name="{name}" value="{}">"#, escape(value)))
        .collect();
    Html(format!(
        r#"<!doctype html><html lang="en"><title>Stand-in for apple</title><h1>Back to Componentor</h1>
<form method="post" action="{}">{hidden}<noscript><button>Go back</button></noscript></form><script>document.forms[0].submit()</script></html>"#,
        escape(&grant["redirect_uri"])
    ))
}

fn apple_id(grant: &Grant) -> String {
    format!("000001.{}.0001", id(grant))
}

fn apple_address(grant: &Grant) -> String {
    if grant.contains_key("hide") {
        format!("{}@privaterelay.appleid.com", id(grant))
    } else {
        grant["email"].clone()
    }
}

fn apple_token(shared: &Shared, form: &Grant) -> Response {
    let grant = form
        .get("code")
        .and_then(|code| shared.grants.lock().unwrap().remove(code))
        .filter(|grant| {
            apple_keys::is_ours(form)
                && form["grant_type"] == "authorization_code"
                && form["redirect_uri"] == grant["redirect_uri"]
        });
    let Some(grant) = grant else {
        return (StatusCode::BAD_REQUEST, axum::Json(json!({ "error": "invalid_grant" }))).into_response();
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let mut claims = json!({
        "iss": "https://appleid.apple.com",
        "aud": apple_keys::CLIENT_ID,
        "sub": apple_id(&grant),
        "email": apple_address(&grant),
        "email_verified": grant.contains_key("verified").to_string(),
        "nonce": grant["nonce"],
        "iat": now,
        "exp": now + 600,
    });
    if grant.contains_key("hide") {
        claims["is_private_email"] = "true".into();
    }
    let token = laravel::str::random(40);
    let answer = json!({
        "access_token": laravel::str::random(40),
        "token_type": "Bearer",
        "expires_in": 3600,
        "refresh_token": token,
        "id_token": apple_keys::signed("RS256", &claims),
    });
    shared.grants.lock().unwrap().insert(token, grant);
    axum::Json(answer).into_response()
}

/// After this, Apple gives the name again.
async fn apple_revoke(State(shared): State<Arc<Shared>>, body: String) -> StatusCode {
    let form = pairs(Some(&body));
    if !apple_keys::is_ours(&form) {
        return StatusCode::BAD_REQUEST;
    }
    if let Some(grant) = form
        .get("token")
        .and_then(|token| shared.grants.lock().unwrap().remove(token))
    {
        shared.named.lock().unwrap().remove(&grant["email"]);
    }
    StatusCode::OK
}

/// What Apple would post to `/auth/apple/notices` about whoever has this address, such as
/// `/apple/notice?type=consent-revoked&email=ann@example.com`.
async fn apple_notice(RawQuery(query): RawQuery) -> axum::Json<Value> {
    let asked = pairs(query.as_deref());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let claims = json!({
        "iss": "https://appleid.apple.com",
        "aud": apple_keys::CLIENT_ID,
        "iat": now,
        "jti": laravel::str::random(20),
        "events": { "type": asked["type"], "sub": apple_id(&asked), "event_time": now },
    });
    axum::Json(json!({ "payload": apple_keys::signed("RS256", &claims) }))
}

/// The ID a provider would have given the person: the same for the same address.
fn id(grant: &Grant) -> String {
    let hash = Sha256::digest(grant["email"].as_bytes());
    u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]).to_string()
}

async fn token(State(shared): State<Arc<Shared>>, Path(provider): Path<String>, body: String) -> Response {
    let mood = *shared.mood.lock().unwrap();
    match mood {
        Mood::Normal => {}
        Mood::Slow => tokio::time::sleep(Duration::from_secs(60)).await,
        Mood::Nonsense => return "<html>We'll be right back</html>".into_response(),
    }

    let form = pairs(Some(&body));
    if provider == "apple" {
        return apple_token(&shared, &form);
    }
    // Each code works once.
    let grant = form
        .get("code")
        .and_then(|code| shared.grants.lock().unwrap().remove(code));
    let same = |name: &str, value: &str| form.get(name).is_some_and(|given| given == value);
    let challenge = |form: &Grant| URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes()));
    let grant = grant.filter(|grant| {
        same("client_id", CLIENT_ID)
            && same("client_secret", CLIENT_SECRET)
            && same("redirect_uri", &grant["redirect_uri"])
            && challenge(&form) == grant["code_challenge"]
    });
    let Some(grant) = grant else {
        return (StatusCode::BAD_REQUEST, axum::Json(json!({ "error": "invalid_grant" }))).into_response();
    };

    let mut answer = json!({ "access_token": laravel::str::random(40), "token_type": "bearer" });
    if provider == "google" {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        answer["id_token"] = id_token(&json!({
            "iss": "https://accounts.google.com",
            "aud": CLIENT_ID,
            "azp": CLIENT_ID,
            "sub": id(&grant),
            "name": grant["name"],
            "email": grant["email"],
            "email_verified": grant.contains_key("verified"),
            "nonce": grant.get("nonce"),
            "iat": now,
            "exp": now + 3600,
        }))
        .into();
    } else {
        let token = answer["access_token"].as_str().unwrap().to_owned();
        shared.grants.lock().unwrap().insert(token, grant);
    }
    axum::Json(answer).into_response()
}

pub fn id_token(claims: &Value) -> String {
    let encode = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.not-a-signature",
        encode(&json!({ "alg": "RS256" })),
        encode(claims)
    )
}

fn bearer(shared: &Shared, headers: &HeaderMap) -> Result<Grant, StatusCode> {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "))
        .and_then(|token| shared.grants.lock().unwrap().get(token).cloned())
        .ok_or(StatusCode::UNAUTHORIZED)
}

/// What GitHub gives without `read:user`: the public profile. This person shows no address there.
async fn github_user(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Result<axum::Json<Value>, StatusCode> {
    let grant = bearer(&shared, &headers)?;
    let id: u64 = id(&grant).parse().unwrap();
    Ok(axum::Json(
        json!({ "id": id, "login": "stand-in", "name": grant["name"], "email": null }),
    ))
}

/// Needs `user:email`, as at GitHub.
async fn github_emails(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Result<axum::Json<Value>, StatusCode> {
    let grant = bearer(&shared, &headers)?;
    if !grant["scope"].split(' ').any(|scope| scope == "user:email") {
        return Err(StatusCode::NOT_FOUND);
    }
    let verified = grant.contains_key("verified");
    Ok(axum::Json(
        json!([{ "email": grant["email"], "primary": true, "verified": verified }]),
    ))
}

/// Laravel's own, with other addresses.
struct Google(String);

impl Driver for Google {
    fn authorize_url(&self) -> String {
        format!("{}/google/authorize", self.0)
    }

    fn token_url(&self) -> String {
        format!("{}/google/token", self.0)
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "email", "profile"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        let claims = tokens.id_token()?;
        Ok(Profile {
            id: text(&claims, "sub").unwrap_or_default(),
            name: text(&claims, "name"),
            email: text(&claims, "email").map(|address| Email {
                address,
                verified: claims["email_verified"] == true,
            }),
            raw: claims,
            ..Profile::default()
        })
    }
}

fn text(value: &Value, name: &str) -> Option<String> {
    value[name].as_str().map(str::to_owned)
}
