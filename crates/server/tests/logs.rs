//! What setting up, inviting and signing in leave in the log: nothing that opens anything, and nobody's name or
//! address. This test has a program of its own, because a program can have only one logger that sees everything.

#[path = "all/support.rs"]
#[allow(dead_code, reason = "the other tests use the rest")]
mod support;
#[path = "all/tool.rs"]
#[allow(dead_code, reason = "the other tests use the rest")]
mod tool;

use std::cell::RefCell;
use std::io;

use app::people::links::{About, Purpose, make};
use laravel::testing::prelude::*;
use serde_json::json;
use support::*;
use tool::*;

thread_local! {
    static SAID: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct ToThisThread;

impl io::Write for ToThisThread {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        SAID.with_borrow_mut(|said| said.extend(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[laravel::test]
async fn the_log_opens_nothing_and_names_nobody(app: Application) {
    // With far more details than in production.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(|| ToThisThread)
        .init();
    let mut ann = ann(&app).await;
    let invitation = ann.invite(BO.1, "editor").await;
    let mut bo = Browser::new(&app).await;
    bo.accept(&invitation, "Bosse Secret").await;
    let about = About {
        person: Some(id_of(&app, ANN.1).await),
        ..About::default()
    };
    let (_, link) = make(Purpose::SignIn, about).await.unwrap();
    let mut lost = Browser::new(&app).await;
    lost.open(&link).await;
    lost.post("/dashboard/sign-in/link", &[]).await;
    assert!(lost.who().await.is_some());
    lost.post("/dashboard/profile/password", &[("password", PASSWORD)])
        .await;
    lost.another().sign_in_with(ANN.1, PASSWORD).await;
    lost.another().try_password(ANN.1, "a wrong Secret of mine").await;
    lost.another().try_password(BO.1, "a wrong Secret of mine").await;
    let hash: String = laravel::db::table("passwords").value("hash").await.unwrap().unwrap();
    let wrong = [("email", ANN.1), ("code", "aaaa-bbbb-cccc")];
    lost.post("/dashboard/sign-in/code", &wrong).await;

    // A tool that connects, asks and is refused, with everything it holds.
    shelf(&app);
    let code = allow(&mut ann, &[], &EVERYTHING).await;
    let (_, tokens) = exchange(&app, &code, &[]).await;
    let first = Tool::with(&app, &tokens);
    let mut tool = Tool::with(&app, &tokens);
    let page = json!({ "type": "page", "title": "Private title" });
    let page = tool.call("create_content", page).await;
    let preview = tool.call("get_preview", json!({ "id": page["id"] })).await;
    let preview = preview["link"].as_str().unwrap().to_owned();
    lost.open(&preview).await;
    tool.refused(
        "publish_content",
        json!({ "id": page["id"], "version": page["version"] }),
    )
    .await;
    tool.refresh().await;
    let current = [tool.access.clone(), tool.refresh.clone()];
    // The first refresh token was used already, so this ends the connection. So does the code.
    refresh(&app, &first.refresh, CLAUDE).await;
    exchange(&app, &code, &[]).await;
    assert!(!tool.works().await);

    let said = String::from_utf8(SAID.take()).unwrap();
    assert!(!said.is_empty(), "the logger sees nothing, so the test proves nothing");
    let codes = [&invitation, &link, &preview].map(|link| link.rsplit('#').next().unwrap().to_owned());
    for secret in codes
        .iter()
        .map(String::as_str)
        .chain([&code, &first.access, &first.refresh, &current[0], &current[1]].map(String::as_str))
        .chain([ANN.0, ANN.1, BO.1, "Bosse Secret", "aaaa-bbbb-cccc", "Private title"])
        .chain([PASSWORD, "wrong Secret", "$argon2", hash.rsplit('$').next().unwrap()])
    {
        let line = said.lines().find(|line| line.contains(secret));
        assert!(line.is_none(), "{secret}: {line:?}");
    }
}
