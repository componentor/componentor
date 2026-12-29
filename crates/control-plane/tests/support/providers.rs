//! A browser that signs in, and what Google, GitHub and Apple answer. The app runs all of its real code and
//! Laravel's, against the providers' real addresses. Only the replies are made here.

use std::net::IpAddr;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::Application;
use laravel::http::client::{self, HttpFake, Request};
use laravel::testing::{MakesHttpRequests, TestRequest, TestResponse};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::sent_cookie;
use super::stand_in::{CLIENT_ID, CLIENT_SECRET, apple_keys, id_token};

/// Someone with an account at a provider.
#[derive(Debug, Clone, Copy)]
pub struct Someone {
    pub id: u64,
    pub name: &'static str,
    pub email: &'static str,
    pub verified: bool,
}

pub const ANN: Someone = Someone {
    id: 1,
    name: "Ann",
    email: "ann@example.com",
    verified: true,
};
pub const BO: Someone = Someone {
    id: 2,
    name: "Bo",
    email: "bo@example.com",
    verified: true,
};

/// What the app asked a provider for.
#[derive(Debug, Clone)]
pub struct Trip {
    pub provider: &'static str,
    pub query: Vec<(String, String)>,
}

impl Trip {
    pub fn get(&self, name: &str) -> &str {
        self.query
            .iter()
            .find(|(given, _)| given == name)
            .map_or("", |(_, value)| value)
    }

    /// The claims in an honest ID token for this trip.
    pub fn claims(&self, someone: Someone) -> Value {
        if self.provider == "apple" {
            return json!({
                "iss": "https://appleid.apple.com",
                "aud": apple_keys::CLIENT_ID,
                "sub": someone.id.to_string(),
                "email": someone.email,
                "email_verified": someone.verified.to_string(),
                "nonce": self.get("nonce"),
                "exp": laravel::now().timestamp().as_second() + 600,
            });
        }
        json!({
            "iss": "https://accounts.google.com",
            "aud": CLIENT_ID,
            "azp": CLIENT_ID,
            "sub": someone.id.to_string(),
            "name": someone.name,
            "email": someone.email,
            "email_verified": someone.verified,
            "nonce": self.get("nonce"),
            "exp": laravel::now().timestamp().as_second() + 3600,
        })
    }

    /// A code that the provider will exchange for what `claims` says.
    pub fn code(&self, claims: &Value) -> String {
        URL_SAFE_NO_PAD.encode(json!({ "claims": claims, "challenge": self.get("code_challenge") }).to_string())
    }

    pub fn answer(&self, someone: Someone) -> String {
        self.answer_with(&self.claims(someone))
    }

    pub fn answer_with(&self, claims: &Value) -> String {
        format!("code={}&state={}", self.code(claims), self.get("state"))
    }
}

fn open(code: &str) -> Value {
    URL_SAFE_NO_PAD
        .decode(code)
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// The token address of either provider. It checks what a real one checks.
fn exchange(request: &Request) -> client::FakeResponse {
    let form = request.data();
    let granted = open(form["code"].as_str().unwrap_or_default());
    let verifier = form["code_verifier"].as_str().unwrap_or_default();
    let honest = granted["challenge"] == URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
        && form["client_id"] == CLIENT_ID
        && form["client_secret"] == CLIENT_SECRET;
    if !honest {
        return client::response().status(400).json(json!({ "error": "invalid_grant" }));
    }
    client::response().json(json!({
        "access_token": form["code"],
        "token_type": "bearer",
        "id_token": id_token(&granted["claims"]),
    }))
}

fn claims_of_bearer(request: &Request) -> Value {
    let header = request.header("authorization").unwrap_or_default();
    open(header.strip_prefix("Bearer ").unwrap_or_default())["claims"].clone()
}

/// Apple's token address. A code from [`Trip::code`] holds what it's worth.
pub fn apple_exchange(request: &Request) -> client::FakeResponse {
    let form = form_of(request);
    let granted = open(form.get("code").map(String::as_str).unwrap_or_default());
    if !apple_keys::is_ours(&form)
        || form["grant_type"] != "authorization_code"
        || form["redirect_uri"] != "http://localhost/auth/apple/callback"
        || granted["claims"].is_null()
    {
        return client::response().status(400).json(json!({ "error": "invalid_grant" }));
    }
    client::response().json(json!({
        "access_token": "an access token",
        "refresh_token": format!("the refresh token of {}", granted["claims"]["sub"].as_str().unwrap_or_default()),
        "token_type": "Bearer",
        "expires_in": 3600,
        "id_token": id_token(&granted["claims"]),
    }))
}

fn apple_revoke(request: &Request) -> client::FakeResponse {
    let is_ours = apple_keys::is_ours(&form_of(request));
    client::response().status(if is_ours { 200 } else { 400 })
}

pub fn form_of(request: &Request) -> std::collections::HashMap<String, String> {
    url::form_urlencoded::parse(request.body()).into_owned().collect()
}

/// The tokens that Apple was asked to cancel.
pub fn revoked(http: &HttpFake) -> Vec<String> {
    http.sent()
        .iter()
        .filter(|request| request.url().ends_with("/auth/revoke"))
        .map(|request| form_of(request)["token"].clone())
        .collect()
}

/// Google, GitHub and Apple as they should be. Nothing else can be reached.
pub fn honest() -> HttpFake {
    client::fake()
        .with("https://oauth2.googleapis.com/token", exchange)
        .with("https://github.com/login/oauth/access_token", exchange)
        .with("https://api.github.com/user/emails", |request: &Request| {
            let claims = claims_of_bearer(request);
            client::response().json(json!([
                { "email": claims["email"], "primary": true, "verified": claims["email_verified"] },
                { "email": "other@example.com", "primary": false, "verified": true },
            ]))
        })
        .with("https://api.github.com/user", |request: &Request| {
            let claims = claims_of_bearer(request);
            let id: u64 = claims["sub"].as_str().unwrap().parse().unwrap();
            client::response().json(json!({ "id": id, "login": "someone", "name": claims["name"], "email": null }))
        })
        .with("https://appleid.apple.com/auth/token", apple_exchange)
        .with("https://appleid.apple.com/auth/revoke", apple_revoke)
        .with("https://appleid.apple.com/auth/keys", |_: &Request| {
            client::response().json(apple_keys::public())
        })
        .prevent_stray_requests()
}

/// A browser: it keeps the session cookie, exactly as the app sets it.
#[derive(Clone)]
pub struct Browser<'a> {
    pub app: &'a Application,
    pub cookie: Option<String>,
    pub ip: IpAddr,
}

impl<'a> Browser<'a> {
    pub fn new(app: &'a Application) -> Self {
        Self {
            app,
            cookie: None,
            ip: [127, 0, 0, 1].into(),
        }
    }

    /// The same browser, talking to another copy of the app.
    pub fn through<'b>(&self, app: &'b Application) -> Browser<'b> {
        Browser {
            app,
            cookie: self.cookie.clone(),
            ip: self.ip,
        }
    }

    async fn send(&mut self, request: TestRequest) -> TestResponse {
        let request = match &self.cookie {
            Some(cookie) => request.header("cookie", cookie),
            None => request,
        };
        let response = request.with_ip(self.ip).await;
        if let Some(set) = sent_cookie(&response) {
            let cookie = set.split(';').next().unwrap().to_owned();
            self.cookie = (!set.contains("Max-Age=0")).then_some(cookie);
        }
        response
    }

    pub async fn get(&mut self, path: &str) -> TestResponse {
        self.send(self.app.get(path)).await
    }

    pub async fn post(&mut self, path: &str, form: &[(&str, &str)]) -> TestResponse {
        self.send(self.app.post(path).form(form)).await
    }

    pub async fn with(&mut self, method: &str, path: &str, form: &[(&str, &str)]) -> TestResponse {
        let request = self.app.request(method.parse().unwrap(), path);
        let request = if ["GET", "HEAD", "OPTIONS"].contains(&method) {
            request
        } else {
            request.form(form)
        };
        self.send(request).await
    }

    /// Go on to wherever an answer leads, until a page shows.
    pub async fn follow(&mut self, answer: &TestResponse) -> TestResponse {
        let mut next = answer.header("location").expect("it leads somewhere").to_owned();
        for _ in 0..3 {
            let page = self.get(&next).await;
            match page.header("location") {
                Some(on) => next = on.to_owned(),
                None => return page,
            }
        }
        panic!("it never gets to a page: {next}");
    }

    /// Press "Continue with …".
    pub async fn leave(&mut self, provider: &'static str, purpose: &str) -> Trip {
        self.leave_for(provider, &[("for", purpose)]).await
    }

    pub async fn leave_for(&mut self, provider: &'static str, form: &[(&str, &str)]) -> Trip {
        let response = self.post(&format!("/auth/{provider}"), form).await;
        response.assert_status(303);
        let location = url::Url::parse(response.header("location").unwrap()).unwrap();
        Trip {
            provider,
            query: location.query_pairs().into_owned().collect(),
        }
    }

    /// Come back from the provider with a query.
    pub async fn arrive(&mut self, provider: &str, query: &str) -> TestResponse {
        if provider == "apple" {
            self.post_back(query).await;
            return self.get("/auth/apple/return").await;
        }
        self.get(&format!("/auth/{provider}/callback?{query}")).await
    }

    /// Apple's own form, from Apple's own site. So the browser leaves the cookie out, and gets none.
    pub async fn post_back(&self, form: &str) {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(form.as_bytes()).into_owned().collect();
        let request = self
            .app
            .post("/auth/apple/callback")
            .header("origin", "https://appleid.apple.com")
            .header("sec-fetch-site", "cross-site")
            .form(&form);
        let answer = request.with_ip(self.ip).await;
        answer
            .assert_status(303)
            .assert_redirect_to("/auth/apple/return")
            .assert_header_missing("set-cookie");
    }

    /// To a provider and back, as someone.
    pub async fn go(&mut self, provider: &'static str, purpose: &str, someone: Someone) -> TestResponse {
        let trip = self.leave(provider, purpose).await;
        let answer = self.app.scope(async || trip.answer(someone)).await;
        self.arrive(provider, &answer).await
    }

    pub async fn sign_in(&mut self, provider: &'static str, someone: Someone) {
        self.go(provider, "sign-in", someone)
            .await
            .assert_redirect_to("/account");
    }

    /// Sign in for the first time, and make an account.
    pub async fn sign_up(&mut self, provider: &'static str, someone: Someone) {
        self.go(provider, "sign-in", someone)
            .await
            .assert_redirect_to("/sign-in/new-login");
        self.create().await.assert_redirect_to("/account");
    }

    pub async fn create(&mut self) -> TestResponse {
        let terms = async || app::legal::Edition::now(self.app.config()).version();
        let terms = self.app.scope(terms).await;
        self.post("/sign-in/new-login/create", &[("terms", &terms)]).await
    }

    pub async fn connect(&mut self, provider: &'static str, someone: Someone) -> TestResponse {
        self.go(provider, "connect", someone).await
    }

    /// The contact address on the page with their details, if someone is signed in.
    pub async fn who(&mut self) -> Option<String> {
        let page = self.get("/account/details").await;
        if page.status() == 303 {
            page.assert_redirect_to("/sign-in");
            return None;
        }
        page.assert_ok();
        let text = page.text();
        // One of several to choose from, or the only one.
        let address = match text.split_once("\" required checked> <span>") {
            Some((_, after)) => after,
            None => text.split_once("Now it’s <b>").unwrap().1,
        };
        Some(address.split('<').next().unwrap().to_owned())
    }
}
