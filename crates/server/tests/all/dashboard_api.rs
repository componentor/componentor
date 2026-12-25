//! The API with the dashboard's session: who gets in, and that no other site can use someone's cookie.

use componentor_core::Kind;
use componentor_core::ports::Storage as _;
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col, values};
use laravel::http::Method;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value as Json, json};

use crate::support::*;

const POSTS: &str = "/api/v1/content/post";
/// Another site, and another part of the same one, such as a shop on a subdomain.
const ELSEWHERE: [&str; 2] = ["cross-site", "same-site"];

fn new_post(app: &Application) -> TestRequest {
    app.post(POSTS).json(json!({ "title": "Bread" }))
}

/// Write as the dashboard does.
async fn write(browser: &mut Browser<'_>) -> TestResponse {
    let request = new_post(browser.app).header("sec-fetch-site", "same-origin");
    browser.send(request).await
}

async fn posts() -> u64 {
    count("posts").await
}

fn signed_out(response: &TestResponse) {
    assert_eq!(response.status().as_u16(), 401, "{}", response.text());
    assert_eq!(response.json()["error"]["code"], "signed_out");
}

/// Whoever is signed in is known by the session, and works through the dashboard.
#[laravel::test]
async fn whoever_is_signed_in_can_use_the_api(app: Application) {
    let mut ann = ann(&app).await;
    let made: Json = write(&mut ann).await.assert_status(201).json();
    let anns = id_of(&app, ANN.1).await.to_string();
    assert_eq!(made["author"], anns.as_str());
    let path = format!("/api/v1/entries/{}/history", made["id"].as_str().unwrap());
    let history = ann.get(&path).await.assert_ok().text();
    assert!(history.contains(&anns) && history.contains("dashboard"), "{history}");

    // The roles of the core decide, and not the way in.
    let mut bo = invited(&mut ann, BO, "subscriber").await;
    write(&mut bo).await.assert_status(403);
    bo.get(POSTS).await.assert_ok();
    assert_eq!(posts().await, 1);

    // Nobody gets a session by asking.
    let mut stranger = Browser::new(&app).await;
    signed_out(&stranger.get(POSTS).await);
    signed_out(&write(&mut stranger).await);
    assert_eq!(stranger.cookie, None);
}

/// The browser adds the cookie to these too.
#[laravel::test]
async fn another_site_can_not_use_someones_cookie(app: Application) {
    let mut ann = ann(&app).await;
    let made: Json = write(&mut ann).await.json();
    let entry = format!("/api/v1/entries/{}", made["id"].as_str().unwrap());
    for from in ELSEWHERE {
        for request in [
            new_post(&app),
            app.post(format!("{entry}/trash")).json(json!({})),
            app.delete(&entry).json(json!({})),
            // What a form can send without asking the browser first.
            app.post(POSTS)
                .header("content-type", "text/plain")
                .body(r#"{"title":"Forged"}"#),
            app.get(&entry),
        ] {
            signed_out(&ann.send(request.header("sec-fetch-site", from)).await);
        }
        // Laravel lets a form say that it's another method.
        let form = app
            .post(format!("{entry}?_method=DELETE"))
            .form([("_method", "DELETE")]);
        let answer = ann.send(form.header("sec-fetch-site", from)).await;
        assert!(answer.status().is_client_error(), "{}", answer.status());
    }
    // Nothing says that it comes from one of our pages.
    for from in ["none", ""] {
        signed_out(&ann.send(new_post(&app).header("sec-fetch-site", from)).await);
    }
    assert_eq!(posts().await, 1);
    // Nobody was signed out by it.
    ann.get(&entry).await.assert_ok();
}

/// No answer lets the scripts of another site read it, or send something that needs permission first.
#[laravel::test]
async fn no_other_origin_is_allowed(app: Application) {
    let mut ann = ann(&app).await;
    for origin in ["https://evil.example", "https://shop.example.com", "null"] {
        for path in [POSTS, "/api/v1", "/api/v1/status", "/dashboard"] {
            let read = ann.send(app.get(path).header("origin", origin)).await;
            let asks = app
                .request(Method::OPTIONS, path)
                .header("origin", origin)
                .header("access-control-request-method", "POST")
                .header("access-control-request-headers", "content-type");
            let asked = ann.send(asks).await;
            for answer in [read, asked] {
                for name in ["origin", "credentials", "methods", "headers"] {
                    let name = format!("access-control-allow-{name}");
                    assert_eq!(answer.header(&name), None, "{path} for {origin}: {name}");
                }
            }
        }
    }
}

/// With a cookie that was good a moment ago.
#[laravel::test]
async fn a_session_that_is_over_opens_nothing(app: Application) {
    let mut ann = ann(&app).await;
    // Signed out here, with a copy of the cookie left.
    let mut copy = ann.another();
    copy.cookie.clone_from(&ann.cookie);
    write(&mut copy).await.assert_status(201);
    ann.post("/dashboard/sign-out", &[]).await;
    signed_out(&write(&mut copy).await);

    // Signed out from another browser.
    ann.sign_in().await;
    let mut phone = ann.another();
    phone.sign_in().await;
    write(&mut phone).await.assert_status(201);
    ann.post("/dashboard/profile/sessions", &[]).await;
    signed_out(&write(&mut phone).await);

    // A new round has begun, and the session of the one before was only saved after that.
    write(&mut ann).await.assert_status(201);
    let anns = id_of(&app, ANN.1).await;
    let next = values! { session_round: col("session_round") + 1 };
    db::table("people")
        .filter(col("id").eq(anns))
        .update(next)
        .await
        .unwrap();
    signed_out(&write(&mut ann).await);
    ann.sign_in().await;

    // Removed from the site.
    let mut bo = invited(&mut ann, BO, "author").await;
    write(&mut bo).await.assert_status(201);
    let bos = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{bos}/remove"), &[]).await;
    signed_out(&write(&mut bo).await);
    signed_out(&bo.get(POSTS).await);
    assert_eq!(posts().await, 4);
}

/// The same session goes on, and what it may do is what the database says now.
#[laravel::test]
async fn a_lost_role_or_status_counts_at_once(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    write(&mut bo).await.assert_status(201);
    let bos = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{bos}/role"), &[("role", "subscriber")])
        .await;
    write(&mut bo).await.assert_status(403);

    // Not active any more, with everything else as it was.
    db::table("users")
        .filter(col("id").eq(bos))
        .update(values! { status: "inactive" })
        .await
        .unwrap();
    signed_out(&write(&mut bo).await);
    signed_out(&bo.get(POSTS).await);
    assert_eq!(posts().await, 1);
    let user = LaravelStore::new()
        .load(Kind::User, app::changes::id(bos))
        .await
        .unwrap();
    assert!(user.is_some());
}
