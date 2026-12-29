//! An AI tool, as a site sees one: it registers or has a document, sends its person to the site, gets tokens and
//! calls the MCP server.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::connections::documents::{Documents, Fetched};
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::http::client::reqwest::Url;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::support::Browser;

pub const SITE: &str = "http://localhost";
pub const MCP: &str = "http://localhost/mcp";
pub const CLAUDE: &str = "https://claude.ai/oauth/client";
pub const BACK: &str = "https://claude.ai/api/mcp/auth_callback";
pub const VERIFIER: &str = "a-secret-that-only-the-tool-knows-0123456789";

/// The internet, with only the documents that a test put there. It counts what is asked.
#[derive(Default)]
pub struct Shelf {
    documents: Mutex<BTreeMap<String, Vec<u8>>>,
    asked: Mutex<usize>,
}

impl Shelf {
    pub fn put(&self, address: &str, json: &Value) {
        let body = json.to_string().into_bytes();
        self.documents.lock().unwrap().insert(address.into(), body);
    }

    pub fn asked(&self) -> usize {
        *self.asked.lock().unwrap()
    }
}

#[async_trait]
impl Documents for Shelf {
    async fn fetch(&self, address: &Url) -> Option<Fetched> {
        *self.asked.lock().unwrap() += 1;
        let body = self.documents.lock().unwrap().get(address.as_str())?.clone();
        Some(Fetched {
            body,
            keep_for: Duration::from_mins(5),
        })
    }
}

/// Put Claude's document, and others, where the site finds them.
pub fn shelf(app: &Application) -> Arc<Shelf> {
    let shelf = Arc::new(Shelf::default());
    shelf.put(CLAUDE, &document(CLAUDE, "Claude", &[BACK]));
    app.swap_as::<dyn Documents>(shelf.clone());
    shelf
}

pub fn document(client_id: &str, name: &str, redirects: &[&str]) -> Value {
    json!({ "client_id": client_id, "client_name": name, "redirect_uris": redirects })
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

/// The address that a tool sends its person to. `change` replaces or takes away what is usual.
pub fn authorize(change: &[(&str, Option<&str>)]) -> String {
    let challenge = challenge(VERIFIER);
    let mut all = BTreeMap::from([
        ("response_type", "code"),
        ("client_id", CLAUDE),
        ("redirect_uri", BACK),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("resource", MCP),
        ("scope", "site"),
        ("state", "the state"),
    ]);
    for (name, value) in change {
        match value {
            Some(value) => all.insert(name, value),
            None => all.remove(name),
        };
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(all)
        .finish();
    format!("/oauth/authorize?{query}")
}

/// Follow a tool's link, up to the page where the person decides.
pub async fn arrive(browser: &mut Browser<'_>, change: &[(&str, Option<&str>)]) -> String {
    let response = browser.get(&authorize(change)).await;
    assert_eq!(response.status(), 303, "{}", response.text());
    let page = response.header("location").unwrap().to_owned();
    let page = page.strip_prefix(SITE).unwrap_or(&page).to_owned();
    assert!(page.starts_with("/dashboard/connect/"), "{page}");
    page
}

/// What the address that someone is sent to says after the `?`.
pub fn answer(response: &TestResponse) -> BTreeMap<String, String> {
    assert_eq!(response.status(), 303, "{}", response.text());
    let to = Url::parse(response.header("location").unwrap()).unwrap();
    to.query_pairs().into_owned().collect()
}

pub const USUAL: [(&str, &str); 3] = [("read", "on"), ("write", "on"), ("answer", "allow")];
pub const EVERYTHING: [(&str, &str); 8] = [
    ("read", "on"),
    ("write", "on"),
    ("trash", "on"),
    ("types", "on"),
    ("upload", "on"),
    ("templates", "on"),
    ("publish", "on"),
    ("answer", "allow"),
];

/// Let a tool connect, and give the code that it gets.
pub async fn allow(browser: &mut Browser<'_>, change: &[(&str, Option<&str>)], form: &[(&str, &str)]) -> String {
    let page = arrive(browser, change).await;
    browser.get(&page).await.assert_ok();
    let answer = answer(&browser.post(&page, form).await);
    assert_eq!(answer["iss"], SITE);
    answer["code"].clone()
}

pub struct Tool<'a> {
    pub app: &'a Application,
    pub access: String,
    pub refresh: String,
}

pub async fn token(app: &Application, form: &[(&str, &str)]) -> (u16, Value) {
    let response = app.post("/oauth/token").form(form).await;
    assert_eq!(response.header("cache-control"), Some("no-store"));
    (response.status().as_u16(), response.json())
}

pub async fn exchange(app: &Application, code: &str, change: &[(&str, &str)]) -> (u16, Value) {
    let mut form = BTreeMap::from([
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", CLAUDE),
        ("redirect_uri", BACK),
        ("code_verifier", VERIFIER),
        ("resource", MCP),
    ]);
    form.extend(change.iter().copied());
    token(app, &form.into_iter().collect::<Vec<_>>()).await
}

pub async fn refresh(app: &Application, refresh: &str, client: &str) -> (u16, Value) {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", client),
        ("resource", MCP),
    ];
    token(app, &form).await
}

impl<'a> Tool<'a> {
    pub fn with(app: &'a Application, tokens: &Value) -> Self {
        let text = |name: &str| tokens[name].as_str().unwrap().to_owned();
        Self {
            app,
            access: text("access_token"),
            refresh: text("refresh_token"),
        }
    }

    /// Claude, connected by whoever is signed in.
    pub async fn connect(browser: &mut Browser<'a>, form: &[(&str, &str)]) -> Self {
        let code = allow(browser, &[], form).await;
        let (status, tokens) = exchange(browser.app, &code, &[]).await;
        assert_eq!(status, 200, "{tokens}");
        Self::with(browser.app, &tokens)
    }

    pub async fn refresh(&mut self) {
        let (status, tokens) = refresh(self.app, &self.refresh, CLAUDE).await;
        assert_eq!(status, 200, "{tokens}");
        *self = Self::with(self.app, &tokens);
    }

    pub fn request(&self, method: &str, params: Value) -> TestRequest {
        let mut params = params;
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": { "name": "A test", "version": "1" },
        });
        let name = params["name"].as_str().map(str::to_owned);
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let request = self
            .app
            .post("/mcp")
            .json(body)
            .token(&self.access)
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", method);
        match name {
            Some(name) => request.header("mcp-name", name),
            None => request,
        }
    }

    /// What the server answers. The program keeps the envelope.
    pub async fn ask(&self, method: &str, params: Value) -> Value {
        let response = self.request(method, params).await;
        assert_eq!(response.status(), 200, "{}", response.text());
        response.json()["result"].take()
    }

    /// Whether the connection still works.
    pub async fn works(&self) -> bool {
        match self.request("tools/list", json!({})).await.status().as_u16() {
            200 => true,
            401 => false,
            other => panic!("{other}"),
        }
    }

    pub async fn try_call(&self, name: &str, arguments: Value) -> Result<Value, Value> {
        let mut result = self
            .ask("tools/call", json!({ "name": name, "arguments": arguments }))
            .await;
        assert_eq!(result["resultType"], "complete");
        let said: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(said, result["structuredContent"]);
        if result["isError"] == true {
            Err(result["structuredContent"]["error"].take())
        } else {
            Ok(result["structuredContent"].take())
        }
    }

    pub async fn call(&self, name: &str, arguments: Value) -> Value {
        match self.try_call(name, arguments).await {
            Ok(json) => json,
            Err(error) => panic!("{name}: {error}"),
        }
    }

    /// Why the site refuses a call.
    pub async fn refused(&self, name: &str, arguments: Value) -> String {
        let error = self.try_call(name, arguments).await.expect_err(name);
        assert_eq!(error["code"], "refused", "{error}");
        error["message"].as_str().unwrap().to_owned()
    }
}
