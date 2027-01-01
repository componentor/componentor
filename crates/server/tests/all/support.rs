//! A browser at the dashboard, with a device that makes passkeys.

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use sha2::{Digest as _, Sha256};
use std::net::IpAddr;
use std::process::{Child, Command, Output, Stdio};

use app::changes;
use app::people::links::{self, Purpose};
use componentor_accounts::testing::copies::with_a_migrated_database;
use componentor_accounts::testing::device::Device;
use componentor_accounts::testing::pages::sent_cookie;
use componentor_core::Actor;
use componentor_core::access::roles;
use componentor_core::ports::Storage;
use componentor_core::record::{Kind, Record, Scalar};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};

/// Whoever needs a lock on a file for itself has this shared. It's held alone while a program starts.
pub use app::media::worker::STARTING_PROGRAMS;

/// Runs a test with the URL of a new database that is ready for the site. The tables are copied where making them takes long.
pub async fn with_site(test: impl AsyncFnOnce(&str)) {
    with_a_migrated_database(app::configure, env!("CARGO_MANIFEST_DIR"), test)
        .await
        .unwrap();
}

/// Start another program.
pub async fn start_program(command: &mut Command) -> Child {
    let _alone = STARTING_PROGRAMS.write().await;
    command.spawn().unwrap()
}

/// Run another program to its end.
pub async fn run_program(command: &mut Command) -> Output {
    run_program_with(command, Stdio::null()).await
}

/// Run another program to its end, with something sent to it.
pub async fn run_program_with(command: &mut Command, sent: Stdio) -> Output {
    let command = command.stdin(sent).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = start_program(command).await;
    tokio::task::spawn_blocking(move || child.wait_with_output())
        .await
        .unwrap()
        .unwrap()
}

pub const ANN: (&str, &str) = ("Ann Berg", "ann@example.com");
pub const BO: (&str, &str) = ("Bo", "bo@example.com");
/// A password that nothing is wrong with.
pub const PASSWORD: &str = "quiet Æbler under a bridge";

pub struct Browser<'a> {
    pub app: &'a Application,
    pub cookie: Option<String>,
    pub ip: IpAddr,
    pub device: Device,
}

impl<'a> Browser<'a> {
    pub async fn new(app: &'a Application) -> Self {
        Self {
            app,
            cookie: None,
            ip: [192, 0, 2, 1].into(),
            device: app.scope(async || Device::new()).await,
        }
    }

    /// The same device in another browser, where nobody is signed in.
    pub fn another(&self) -> Self {
        Self {
            app: self.app,
            cookie: None,
            ip: self.ip,
            device: self.device.clone(),
        }
    }

    pub async fn send(&mut self, request: TestRequest) -> TestResponse {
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

    /// Go to the page that an answer leads to.
    pub async fn follow(&mut self, answer: &TestResponse) -> TestResponse {
        let next = answer.header("location").expect("it leads somewhere").to_owned();
        let page = self.get(&next).await;
        page.assert_ok();
        page
    }

    /// Call the API as a page of the dashboard does, and give what it says.
    pub async fn api(&mut self, path: &str, body: Value) -> Value {
        let (status, json) = self.try_api(path, body).await;
        assert!(status < 300, "{path}: {status} {json}");
        json
    }

    pub async fn try_api(&mut self, path: &str, body: Value) -> (u16, Value) {
        let request = self.app.post(format!("/api/v1{path}")).json(body);
        let response = self.send(request.header("sec-fetch-site", "same-origin")).await;
        (response.status().as_u16(), response.json())
    }

    pub async fn get_api(&mut self, path: &str) -> Value {
        let request = self.app.get(format!("/api/v1{path}"));
        let response = self.send(request.header("sec-fetch-site", "same-origin")).await;
        response.assert_ok();
        response.json()
    }

    /// A new entry of a type, with one paragraph.
    pub async fn write(&mut self, ty: &str, title: &str, text: &str) -> Value {
        let content = json!({ "root": [{ "type": "core/paragraph", "props": { "text": text } }] });
        self.api(&format!("/content/{ty}"), json!({ "title": title, "content": content }))
            .await
    }

    /// Do something to an entry that names the version it saw, such as `publish`.
    pub async fn act(&mut self, entry: &Value, action: &str) -> Value {
        let body = match action {
            "publish" | "discard" => json!({ "version": entry["version"] }),
            _ => json!({}),
        };
        let id = entry["id"].as_str().unwrap();
        self.api(&format!("/entries/{id}/{action}"), body).await
    }

    /// What the script gets when it asks what to ask the device.
    pub async fn ask(&mut self, path: &str, form: &[(&str, &str)]) -> Value {
        let response = self.post(path, form).await;
        response.assert_ok();
        response.json()
    }

    /// Fill in a form, let the device make a passkey for it, and send it.
    pub async fn make_passkey(&mut self, ask: &str, send: &str, form: &[(&str, &str)]) -> TestResponse {
        let options = self.ask(ask, form).await;
        assert!(options["publicKey"].is_object(), "{options}");
        let reply = self.device.make(&options).to_string();
        self.post(send, &[form, &[("reply", &reply)]].concat()).await
    }

    pub async fn use_passkey(&mut self, page: &str, form: &[(&str, &str)]) -> TestResponse {
        let options = self.ask(&format!("{page}/passkey"), form).await;
        assert!(options["publicKey"].is_object(), "{options}");
        let reply = self.device.answer(&options).to_string();
        self.post(page, &[("reply", &reply)]).await
    }

    pub async fn sign_in(&mut self) {
        self.use_passkey("/dashboard/sign-in", &[])
            .await
            .assert_redirect_to("/dashboard");
    }

    pub async fn try_password(&mut self, email: &str, password: &str) -> TestResponse {
        self.post(
            "/dashboard/sign-in/password",
            &[("email", email), ("password", password)],
        )
        .await
    }

    pub async fn sign_in_with(&mut self, email: &str, password: &str) {
        self.try_password(email, password)
            .await
            .assert_redirect_to("/dashboard");
    }

    /// The name of whoever is signed in.
    pub async fn who(&mut self) -> Option<String> {
        let page = self.get("/dashboard").await;
        if page.status() == 303 {
            page.assert_redirect_to("/dashboard/sign-in");
            return None;
        }
        page.assert_ok();
        let text = page.text();
        let after = text.split("aria-hidden=\"true\">").find_map(|part| {
            let (_, rest) = part.split_once("</i><span>")?;
            rest.split('<').next()
        });
        Some(after.unwrap().to_owned())
    }

    /// Open a link, as the script on its page does.
    pub async fn open(&mut self, link: &str) -> TestResponse {
        let (page, code) = link.split_once('#').unwrap();
        assert!(page.ends_with("/dashboard/link"), "{page}");
        self.post("/dashboard/link", &[("code", code)]).await
    }

    /// Open the setup with a new link.
    pub async fn open_setup(&mut self) {
        let link = self
            .app
            .scope(async || app::people::setup::new_link().await)
            .await
            .unwrap()
            .unwrap();
        self.open(&link).await.assert_redirect_to("/dashboard/setup");
    }

    /// Invite someone, and give the link.
    pub async fn invite(&mut self, email: &str, role: &str) -> String {
        self.post("/dashboard/users/invite", &[("email", email), ("role", role)])
            .await
            .assert_redirect_to("/dashboard/users");
        let page = self.get("/dashboard/users").await.text();
        let link = page.split("id=\"link\" value=\"").nth(1).unwrap();
        // HTML writes the slashes and more in it differently.
        let code = link.split('"').next().unwrap();
        format!("http://localhost/dashboard/link#{}", &code[code.len() - 64..])
    }

    pub async fn accept(&mut self, link: &str, name: &str) -> TestResponse {
        self.open(link).await.assert_redirect_to("/dashboard/invitation");
        self.make_passkey(
            "/dashboard/invitation/passkey",
            "/dashboard/invitation",
            &[("name", name)],
        )
        .await
    }
}

/// A site that Ann has just set up, and Ann's browser.
pub async fn ann(app: &Application) -> Browser<'_> {
    let mut ann = Browser::new(app).await;
    ann.open_setup().await;
    ann.make_passkey("/dashboard/setup/passkey", "/dashboard/setup/site", &site(ANN))
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    ann
}

/// The same, where Ann has a password and no passkey.
pub async fn ann_with_a_password(app: &Application) -> Browser<'_> {
    let mut ann = Browser::new(app).await;
    ann.open_setup().await;
    ann.post(
        "/dashboard/setup/site",
        &[&site(ANN)[..], &[("password", PASSWORD)]].concat(),
    )
    .await
    .assert_redirect_to("/dashboard/profile/codes");
    ann
}

/// Someone whom Ann invited with a role.
pub async fn invited<'a>(ann: &mut Browser<'a>, (name, email): (&str, &str), role: &str) -> Browser<'a> {
    let link = ann.invite(email, role).await;
    let mut browser = Browser::new(ann.app).await;
    browser
        .accept(&link, name)
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    browser
}

pub fn site(who: (&'static str, &'static str)) -> [(&'static str, &'static str); 3] {
    [("title", "The Shop"), ("name", who.0), ("email", who.1)]
}

/// Add a type of the site's own, as an import or a plugin does.
pub async fn own_type(storage: &LaravelStore, name: &str, labels: Value, settings: Value) {
    let record = Record::new(Kind::PostType, changes::new_id().unwrap())
        .with("name", Scalar::Text(name.into()))
        .with("labels", Scalar::Json(labels))
        .with("settings", Scalar::Json(settings))
        .with("source", Scalar::Text("site".into()))
        .with("schema_version", Scalar::Int(1));
    let mut builder = changes::by(Actor::system()).unwrap();
    builder.insert(record).unwrap();
    roles::add_type(storage, &mut builder, name).await.unwrap();
    storage.apply(&builder.build()).await.unwrap();
}

pub async fn id_of(app: &Application, email: &str) -> Uuid {
    app.scope(async || app::people::with_email(email).await)
        .await
        .unwrap()
        .unwrap()
}

pub async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// How often this is in the log.
pub async fn logged(action: &str) -> u64 {
    db::table("audit_log")
        .filter(col("action").eq(action))
        .count()
        .await
        .unwrap()
}

pub async fn links_left(purpose: Purpose) -> usize {
    links::list(purpose).await.unwrap().len()
}

/// The look that a page for visitors has inside it, and the page without it. Fails if a browser would refuse it.
pub fn its_look(page: &TestResponse) -> (String, String) {
    let html = page.text();
    let (before, look) = html.split_once("<style>").unwrap();
    let (look, after) = look.split_once("</style>").unwrap();
    assert!(!after.contains("<style"));
    let hash = BASE64_STANDARD.encode(Sha256::digest(look));
    let policy = page.header("content-security-policy").unwrap();
    assert!(
        policy.contains(&format!("style-src 'sha256-{hash}';")),
        "its own look is refused: {policy}"
    );
    (look.to_owned(), format!("{before}{after}"))
}
