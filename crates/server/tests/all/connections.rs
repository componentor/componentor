//! Connecting an AI tool, and everything that someone who shouldn't could try (record 0006, Decisions 11 to 14, 21
//! and 26).

use app::connections::addresses::Door;
use app::connections::requests::LONGEST;
use app::connections::{self, limits};
use app::people::links;
use componentor_accounts::rate_limits::Who;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_accounts::testing::tries;
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

use crate::support::*;
use crate::tool::*;

const EVIL: &str = "https://evil.example/back";

async fn register(app: &Application, name: &str, redirects: &[&str]) -> String {
    let body = json!({ "client_name": name, "redirect_uris": redirects, "token_endpoint_auth_method": "none" });
    let response = app.post("/oauth/register").json(body).await;
    assert_eq!(response.status(), 201, "{}", response.text());
    response.json()["client_id"].as_str().unwrap().to_owned()
}

/// Each step a tool takes, from the address that someone pasted.
#[laravel::test]
async fn a_tool_finds_its_own_way_in(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;

    let refused = app.post("/mcp").json(json!({})).await;
    assert_eq!(refused.status(), 401);
    let challenge = refused.header("www-authenticate").unwrap();
    let metadata = "http://localhost/.well-known/oauth-protected-resource/mcp";
    assert_eq!(
        challenge,
        format!("Bearer resource_metadata=\"{metadata}\", scope=\"site\"")
    );

    for path in [
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-protected-resource",
    ] {
        let resource = app.get(path).await.json();
        assert_eq!(resource["resource"], MCP);
        assert_eq!(resource["authorization_servers"], json!([SITE]));
    }
    let server = app.get("/.well-known/oauth-authorization-server").await.json();
    assert_eq!(server["issuer"], SITE);
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    // Claude uses its document only when both of these are there.
    assert_eq!(server["client_id_metadata_document_supported"], true);
    assert_eq!(server["token_endpoint_auth_methods_supported"], json!(["none"]));
    assert_eq!(server["authorization_response_iss_parameter_supported"], true);

    let page = arrive(&mut ann, &[]).await;
    ann.get(&page)
        .await
        .assert_ok()
        .assert_see("Connect an AI tool?")
        .assert_see(ANN.1)
        .assert_see("claude.ai says so.")
        .assert_dont_see("This may not be");
    let response = ann.post(&page, &USUAL).await;
    let to = response.header("location").unwrap();
    assert!(to.starts_with(&format!("{BACK}?code=componentor_code_")), "{to}");
    let answer = answer(&response);
    assert_eq!((answer["state"].as_str(), answer["iss"].as_str()), ("the state", SITE));

    let (status, tokens) = exchange(&app, &answer["code"], &[]).await;
    assert_eq!(
        (status, &tokens["expires_in"], &tokens["token_type"]),
        (200, &json!(900), &json!("Bearer"))
    );
    assert!(Tool::with(&app, &tokens).works().await);
    assert_eq!(logged("connection_added").await, 1);

    // The database can't give anything away.
    let stored: Vec<String> = db::table("connection_tokens").pluck("token_hash").await.unwrap();
    assert_eq!(stored.len(), 3);
    for secret in [&answer["code"], tokens["access_token"].as_str().unwrap()] {
        assert!(!stored.iter().any(|hash| secret.contains(hash.as_str())));
    }
    // The page is done with.
    ann.get(&page)
        .await
        .assert_status(400)
        .assert_see("Start again in the AI tool");
}

/// Strangers can't make the server fetch anything, and a tool can't connect to a browser that is only open.
#[laravel::test]
async fn it_takes_a_person_who_just_proved_who_they_are(app: Application) {
    app.freeze_second();
    let shelf = shelf(&app);
    let mut ann = ann(&app).await;
    let mut other = ann.another();
    let page = arrive(&mut other, &[]).await;
    other
        .get(&page)
        .await
        .assert_redirect_to(format!("/dashboard/sign-in?next={page}"));
    other.post(&page, &USUAL).await.assert_redirect_to("/dashboard/sign-in");
    assert_eq!(shelf.asked(), 0);
    other
        .use_passkey("/dashboard/sign-in", &[("next", &page)])
        .await
        .assert_redirect_to(&page);
    other.get(&page).await.assert_ok();
    assert_eq!(shelf.asked(), 1);

    let page = arrive(&mut ann, &[]).await;
    app.travel(11.minutes());
    let confirm = format!("/dashboard/confirm?next={page}");
    ann.get(&page).await.assert_redirect_to(&confirm);
    ann.post(&page, &USUAL).await.assert_redirect_to(&confirm);
    assert_eq!(count("connections").await, 0);
    ann.use_passkey("/dashboard/confirm", &[("next", &page)])
        .await
        .assert_redirect_to(&page);
    let _ = answer(&ann.post(&page, &USUAL).await)["code"].as_str();
    assert_eq!(count("connections").await, 1);
}

#[laravel::test]
async fn someone_can_say_no(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    for form in [&[("answer", "deny"), ("read", "on")][..], &[("read", "on")]] {
        let page = arrive(&mut ann, &[]).await;
        let answer = answer(&ann.post(&page, form).await);
        assert_eq!(
            (answer["error"].as_str(), answer["iss"].as_str()),
            ("access_denied", SITE)
        );
        assert!(!answer.contains_key("code"));
    }
    assert_eq!(count("connections").await, 0);
}

/// The address may only be one that the tool named, letter by letter. Otherwise nobody is sent anywhere, and the
/// page has no link to it.
#[laravel::test]
async fn nobody_is_sent_to_another_address(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    for other in [
        "https://evil.example/api/mcp/auth_callback",
        "https://claude.ai/api/mcp/auth_callback/../../../evil",
        "https://claude.ai/api/mcp/auth_callback?x=1",
        "https://claude.ai/api/mcp/auth_callback/",
        "https://claude.ai.evil.example/api/mcp/auth_callback",
        "https://claude.ai@evil.example/api/mcp/auth_callback",
        "http://claude.ai/api/mcp/auth_callback",
        "javascript:alert(1)",
        "",
    ] {
        let page = arrive(&mut ann, &[("redirect_uri", Some(other))]).await;
        let response = ann.get(&page).await;
        response.assert_status(400).assert_see("address that isn’t its own");
        assert!(!response.text().contains("evil.example"), "{other}");
        assert_eq!(ann.post(&page, &USUAL).await.status(), 400);
    }
    let twice = format!("{}&redirect_uri=https%3A%2F%2Fevil.example", authorize(&[]));
    let page = ann.get(&twice).await.header("location").unwrap().to_owned();
    assert_eq!(ann.get(&page).await.status(), 400);
    assert_eq!(count("connections").await, 0);
}

/// A mistake of the tool is told to the tool, but only when the person chooses to go back.
#[laravel::test]
async fn a_request_without_pkce_or_for_another_site_is_refused(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    for (name, value, code) in [
        ("code_challenge", None, "invalid_request"),
        ("code_challenge", Some("short"), "invalid_request"),
        ("code_challenge_method", None, "invalid_request"),
        ("code_challenge_method", Some("plain"), "invalid_request"),
        ("response_type", Some("token"), "unsupported_response_type"),
        ("resource", None, "invalid_target"),
        ("resource", Some("https://other.example/mcp"), "invalid_target"),
        ("resource", Some("http://localhost/"), "invalid_target"),
    ] {
        let page = arrive(&mut ann, &[(name, value)]).await;
        let response = ann.get(&page).await;
        response.assert_status(400).assert_see("Back to claude.ai");
        let text = response.text();
        assert!(text.contains(&format!("error={code}")), "{name} {value:?}");
        assert_eq!(ann.post(&page, &USUAL).await.status(), 400);
    }
    assert_eq!(count("connections").await, 0);
}

/// Anybody can send a request, and it's stored until someone decides.
#[laravel::test]
async fn a_stranger_can_store_only_little(app: Application) {
    let with = |length: usize| {
        let start = authorize(&[("state", Some(""))]);
        let query = start.split_once('?').unwrap().1.len();
        authorize(&[("state", Some(&"a".repeat(length - query)))])
    };
    let mut stranger = Browser::new(&app).await;
    stranger.get(&with(LONGEST + 1)).await.assert_status(400);
    assert_eq!(count("sessions").await, 0);
    assert_eq!(stranger.get(&with(LONGEST)).await.status(), 303);
    assert_eq!(count("sessions").await, 1);
    // What means nothing to us isn't kept.
    let mut other = Browser::new(&app).await;
    let more = format!("{}&other={}", authorize(&[]), "b".repeat(1_000));
    assert_eq!(other.get(&more).await.status(), 303);
    let kept: Vec<String> = db::table("sessions").pluck("content").await.unwrap();
    let mut sizes: Vec<_> = kept.iter().map(String::len).collect();
    sizes.sort_unstable();
    assert!(sizes[0] < 1_500 && sizes[1] < 3 * LONGEST, "{sizes:?}");
}

/// One mistake uses a code up, so a thief can't go on trying.
#[laravel::test]
async fn a_stolen_code_is_worth_nothing(app: Application) {
    app.freeze_second();
    let shelf = shelf(&app);
    let other = "https://other.example/client";
    shelf.put(other, &document(other, "Other", &[BACK]));
    let mut ann = ann(&app).await;
    // The other one is a tool that the site knows.
    allow(&mut ann, &[("client_id", Some(other))], &USUAL).await;

    for wrong in [
        [("code_verifier", "another-secret-that-is-as-long-as-the-right-one")],
        // What a tool would send with the plain way of PKCE.
        [("code_verifier", challenge(VERIFIER).leak() as &str)],
        [("client_id", other)],
        [("client_id", "https://unknown.example/client")],
        [("redirect_uri", "https://claude.ai/other")],
    ] {
        let code = allow(&mut ann, &[], &USUAL).await;
        let (status, json) = exchange(&app, &code, &wrong).await;
        assert_eq!((status, &json["error"]), (400, &json!("invalid_grant")), "{wrong:?}");
        assert_eq!(exchange(&app, &code, &[]).await.0, 400, "{wrong:?}");
    }
    let code = allow(&mut ann, &[], &USUAL).await;
    for (wrong, error) in [
        ([("resource", "https://other.example/mcp")], "invalid_target"),
        ([("code_verifier", "")], "invalid_request"),
        ([("client_id", "")], "invalid_request"),
        ([("grant_type", "password")], "unsupported_grant_type"),
    ] {
        let (status, json) = exchange(&app, &code, &wrong).await;
        assert_eq!((status, &json["error"]), (400, &json!(error)));
    }
    app.travel(5.minutes());
    assert_eq!(exchange(&app, &code, &[]).await.0, 400);
}

/// Whoever comes second has a copy, or was robbed. We can't know which, so both are out.
#[laravel::test]
async fn a_code_that_comes_twice_ends_the_connection(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let code = allow(&mut ann, &[], &USUAL).await;
    let (_, tokens) = exchange(&app, &code, &[]).await;
    let tool = Tool::with(&app, &tokens);
    assert!(tool.works().await);
    assert_eq!(exchange(&app, &code, &[]).await.0, 400);
    assert!(!tool.works().await);
    assert_eq!(refresh(&app, &tool.refresh, CLAUDE).await.0, 400);
    assert_eq!((count("connections").await, count("connection_tokens").await), (0, 0));
    assert_eq!(logged("connection_stolen").await, 1);
}

#[laravel::test]
async fn a_refresh_token_works_once(app: Application) {
    let shelf = shelf(&app);
    let other = "https://other.example/client";
    shelf.put(other, &document(other, "Other", &[BACK]));
    let mut ann = ann(&app).await;
    allow(&mut ann, &[("client_id", Some(other))], &USUAL).await;

    let mut tool = Tool::connect(&mut ann, &USUAL).await;
    let first = tool.refresh.clone();
    tool.refresh().await;
    assert_ne!(first, tool.refresh);
    assert!(tool.works().await);
    let (status, json) = refresh(&app, &first, CLAUDE).await;
    assert_eq!((status, &json["error"]), (400, &json!("invalid_grant")));
    // The thief and the tool lose it alike.
    assert!(!tool.works().await);
    assert_eq!(refresh(&app, &tool.refresh, CLAUDE).await.0, 400);

    // In the hands of another tool, it's stolen too.
    let tool = Tool::connect(&mut ann, &USUAL).await;
    assert_eq!(refresh(&app, &tool.refresh, other).await.0, 400);
    assert!(!tool.works().await);
    // An access token is no refresh token, and the other way around.
    let tool = Tool::connect(&mut ann, &USUAL).await;
    assert_eq!(refresh(&app, &tool.access, CLAUDE).await.0, 400);
    assert_eq!(
        app.post("/mcp").json(json!({})).token(&tool.refresh).await.status(),
        401
    );
    assert!(tool.works().await);
}

/// Two copies of the server, and the same token at both at the same moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_refreshes_at_once_never_make_two_connections() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        shelf(one);
        let mut ann = ann(one).await;
        for _ in 0..5 {
            let tool = Tool::connect(&mut ann, &USUAL).await;
            let answers = tokio::join!(refresh(one, &tool.refresh, CLAUDE), refresh(two, &tool.refresh, CLAUDE));
            let mut statuses = [answers.0.0, answers.1.0];
            statuses.sort_unstable();
            assert_eq!(statuses, [200, 400], "{answers:?}");
            let given = if answers.0.0 == 200 { &answers.0.1 } else { &answers.1.1 };
            assert!(!Tool::with(two, given).works().await);
            assert!(!tool.works().await);

            let code = allow(&mut ann, &[], &USUAL).await;
            let answers = tokio::join!(exchange(one, &code, &[]), exchange(two, &code, &[]));
            let mut statuses = [answers.0.0, answers.1.0];
            statuses.sort_unstable();
            assert_eq!(statuses, [200, 400], "{answers:?}");
        }
        assert_eq!(one.scope(async || count("connections").await).await, 0);
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_connection_ends_by_itself(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut tool = Tool::connect(&mut ann, &USUAL).await;
    app.travel(14.minutes());
    assert!(tool.works().await);
    app.travel(1.minute());
    assert!(!tool.works().await);
    tool.refresh().await;
    assert!(tool.works().await);

    // It lives as long as it's used, but for 30 days at most.
    for _ in 0..4 {
        app.travel((6 * 24).hours());
        tool.refresh().await;
        assert!(tool.works().await);
    }
    app.travel((5 * 24).hours());
    tool.refresh().await;
    assert!(tool.works().await);
    app.travel(24.hours());
    assert!(!tool.works().await);
    assert_eq!(refresh(&app, &tool.refresh, CLAUDE).await.0, 400);

    // New ones each time, because the browser's session is over too.
    let mut ann = ann.another();
    ann.sign_in().await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    app.travel((7 * 24).hours());
    assert_eq!(refresh(&app, &tool.refresh, CLAUDE).await.0, 400);
    app.tick("connections:clean-up").await.unwrap();
    assert_eq!((count("connections").await, count("connection_tokens").await), (0, 0));
}

/// That a tool used its connection is written down after the answer, and that can wait while somebody else writes.
#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_was_just_used_goes_on_before_that_is_written() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        one.freeze_second();
        shelf(one);
        let mut ann = ann(one).await;
        let mut tool = Tool::connect(&mut ann, &USUAL).await;
        one.travel((7 * 24 * 60 - 5).minutes());
        tool.refresh().await;
        let last_used = async || {
            let at = one.scope(async || db::table("connections").value::<Timestamp>("last_used_at").await);
            at.await.unwrap().unwrap()
        };
        let began = last_used().await;
        let find = async || {
            one.scope(async || connections::with_token(&tool.access, Door::Mcp).await.unwrap())
                .await
        };
        let written = two.scope(async || {
            db::transaction(async |_| {
                db::table("connections").update(values! { tool: "other" }).await?;
                let connection = find().await.expect("it still works");
                one.scope(async || connections::note_use(&connection)).await;
                one.travel(10.minutes());
                assert_eq!(last_used().await, began, "it isn't written yet");
                assert!(find().await.is_some());
                let listed = one.scope(async || connections::list(None).await).await?;
                assert_eq!(listed.len(), 1);
                Ok(())
            })
            .await
        });
        written.await.unwrap();
        while last_used().await == began {
            tokio::task::yield_now().await;
        }
        one.tick("connections:clean-up").await.unwrap();
        assert!(find().await.is_some());
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn renewing_takes_a_fresh_check_and_gives_30_days(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut tool = Tool::connect(&mut ann, &USUAL).await;
    let page = format!("/dashboard/settings/connections/{}", only_connection().await);
    app.travel((6 * 24).hours());
    tool.refresh().await;
    let mut ann = ann.another();
    ann.sign_in().await;
    app.travel(11.minutes());
    ann.post(&format!("{page}/renew"), &[])
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={page}"));
    ann.use_passkey("/dashboard/confirm", &[]).await;
    ann.post(&format!("{page}/renew"), &[]).await.assert_redirect_to(&page);
    for _ in 0..4 {
        app.travel((6 * 24).hours());
        tool.refresh().await;
        assert!(tool.works().await);
    }
    // 30 days and 11 minutes after the start.
    assert_eq!(logged("connection_renewed").await, 1);
}

async fn only_connection() -> laravel::str::Uuid {
    connections::list(None).await.unwrap()[0].id
}

/// Anyone can register as Claude. What gives them away is where people are sent.
#[laravel::test]
async fn a_false_claude_is_recognized(app: Application) {
    let shelf = shelf(&app);
    let mut ann = ann(&app).await;
    let registered = register(&app, "Claude", &[EVIL]).await;
    let theirs = "https://evil.example/client";
    shelf.put(theirs, &document(theirs, "Cl\u{200b}aude", &[EVIL]));
    for client in [registered.as_str(), theirs] {
        let change = [("client_id", Some(client)), ("redirect_uri", Some(EVIL))];
        let page = arrive(&mut ann, &change).await;
        ann.get(&page)
            .await
            .assert_ok()
            .assert_see("This may not be Claude")
            .assert_see("it belongs to evil.example")
            .assert_see("<b>evil.example</b>");
        let code = answer(&ann.post(&page, &USUAL).await)["code"].clone();
        let (_, tokens) = exchange(&app, &code, &[("client_id", client), ("redirect_uri", EVIL)]).await;
        let entry = Tool::with(&app, &tokens)
            .call("create_content", json!({ "type": "page", "title": "New" }))
            .await;
        // Nor does the history say that Claude did it.
        let history = format!("/dashboard/entries/{}/history", entry["id"].as_str().unwrap());
        ann.get(&history)
            .await
            .assert_see("evil.example")
            .assert_dont_see("Claude");
    }
    // It can't use Claude's own document with its own address either.
    let page = arrive(&mut ann, &[("redirect_uri", Some(EVIL))]).await;
    ann.get(&page).await.assert_status(400);
    // Nor put something in the page through its name.
    let client = register(&app, "<script>alert(1)</script>", &[EVIL]).await;
    let page = arrive(&mut ann, &[("client_id", Some(&client)), ("redirect_uri", Some(EVIL))]).await;
    ann.get(&page)
        .await
        .assert_dont_see_html("<script>alert")
        .assert_see("Nobody has checked that.");
}

/// What Claude, Claude Code and ChatGPT said about themselves on 2026-12-22.
#[laravel::test]
async fn the_tools_that_people_use_are_known(app: Application) {
    let shelf = shelf(&app);
    let mut ann = ann(&app).await;
    let jwt = "urn:ietf:params:oauth:grant-type:jwt-bearer";
    for (site, path, name, back, more) in [
        (
            "claude.ai",
            "oauth/mcp-oauth-client-metadata",
            "Claude",
            "https://claude.ai/api/mcp/auth_callback",
            json!({ "token_endpoint_auth_method": "none" }),
        ),
        (
            "claude.ai",
            "oauth/claude-code-client-metadata",
            "Claude Code",
            "http://localhost/callback",
            json!({ "token_endpoint_auth_method": "none", "application_type": "native" }),
        ),
        (
            "chatgpt.com",
            "oauth/client.json",
            "ChatGPT",
            "https://chatgpt.com/connector_platform_oauth_redirect",
            json!({
                "token_endpoint_auth_method": "private_key_jwt",
                "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
                "token_endpoint_auth_signing_alg": "RS256",
                "jwks_uri": "https://chatgpt.com/oauth/jwks.json",
            }),
        ),
    ] {
        let client = format!("https://{site}/{path}");
        let mut says = json!({
            "client_id": client, "client_name": name, "client_uri": format!("https://{site}"), "redirect_uris": [back],
            "grant_types": ["authorization_code", "refresh_token", jwt], "response_types": ["code"],
        });
        says.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        shelf.put(&client, &says);
        let page = arrive(&mut ann, &[("client_id", Some(&client)), ("redirect_uri", Some(back))]).await;
        ann.get(&page)
            .await
            .assert_ok()
            .assert_see(&format!("{site} says so."))
            .assert_dont_see("This may not be");
        let code = answer(&ann.post(&page, &USUAL).await)["code"].clone();
        let (status, tokens) = exchange(&app, &code, &[("client_id", &client), ("redirect_uri", back)]).await;
        assert_eq!(status, 200, "{tokens}");
    }
}

/// `state` and `scope` are the tool's to send or not.
#[laravel::test]
async fn a_tool_may_ask_with_less(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = arrive(&mut ann, &[("state", None), ("scope", None)]).await;
    let answer = answer(&ann.post(&page, &USUAL).await);
    assert!(!answer.contains_key("state"));
    let (status, tokens) = exchange(&app, &answer["code"], &[]).await;
    assert_eq!((status, &tokens["scope"]), (200, &json!("site")));
}

/// Claude Code listens on a free port, and says so only when it asks.
#[laravel::test]
async fn a_program_on_the_same_computer_can_connect(app: Application) {
    let shelf = shelf(&app);
    let client = "https://claude.ai/oauth/claude-code";
    let named = ["http://localhost/callback", "http://127.0.0.1/callback"];
    shelf.put(client, &document(client, "Claude Code", &named));
    let mut ann = ann(&app).await;
    let there = "http://localhost:3118/callback";
    let change = [("client_id", Some(client)), ("redirect_uri", Some(there))];
    let page = arrive(&mut ann, &change).await;
    ann.get(&page)
        .await
        .assert_see("a program on your computer")
        .assert_dont_see("This may not be");
    let code = answer(&ann.post(&page, &USUAL).await)["code"].clone();
    let same = [("client_id", client), ("redirect_uri", there)];
    let (status, tokens) = exchange(&app, &code, &same).await;
    assert_eq!(status, 200, "{tokens}");
    let page = arrive(
        &mut ann,
        &[
            ("client_id", Some(client)),
            ("redirect_uri", Some("http://localhost:1/other")),
        ],
    )
    .await;
    ann.get(&page).await.assert_status(400);
}

/// The document is what counts when someone connects, not what it said last week.
#[laravel::test]
async fn a_document_is_read_again(app: Application) {
    app.freeze_second();
    let shelf = shelf(&app);
    let mut ann = ann(&app).await;
    allow(&mut ann, &[], &USUAL).await;
    allow(&mut ann, &[], &USUAL).await;
    assert_eq!(shelf.asked(), 1);
    shelf.put(CLAUDE, &document(CLAUDE, "Claude", &["https://claude.ai/new"]));
    app.travel(5.minutes());
    let page = arrive(&mut ann, &[]).await;
    ann.get(&page).await.assert_status(400);
    assert_eq!((shelf.asked(), count("connected_clients").await), (2, 1));
    // One that is about another address than its own is nobody's.
    let false_one = "https://evil.example/claude";
    shelf.put(false_one, &document(CLAUDE, "Claude", &[BACK]));
    for unknown in [false_one, "https://nobody.example/client", "componentor_client_0", ""] {
        let page = arrive(&mut ann, &[("client_id", Some(unknown))]).await;
        ann.get(&page).await.assert_status(400).assert_dont_see("<form");
    }
}

/// Another site can't press the button, nor hide the page under one of its own.
#[laravel::test]
async fn another_site_cant_agree_for_someone(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = arrive(&mut ann, &[]).await;
    let shown = ann.get(&page).await;
    shown.assert_header("x-frame-options", "DENY");
    shown.assert_header_contains("content-security-policy", "frame-ancestors 'none'");
    shown.assert_header("cache-control", "no-store");
    for site in ["cross-site", "same-site"] {
        let forged = app.post(&page).form(USUAL).header("sec-fetch-site", site);
        let status = ann.send(forged).await.status().as_u16();
        assert!((400..500).contains(&status), "{status}");
    }
    // An old browser doesn't say where a form comes from. Then the form has to know a secret.
    let forged = app.post(&page).form(USUAL).header("sec-fetch-site", "");
    let status = ann.send(forged).await.status().as_u16();
    assert!((400..500).contains(&status), "{status}");
    // Someone else's request isn't theirs to answer, also when they know its address.
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get(&page).await.assert_status(400);
    bo.post(&page, &USUAL).await.assert_status(400);
    assert_eq!(count("connections").await, 0);
}

/// A page on the internet can point its own name at this computer, and then call it.
#[laravel::test]
async fn only_the_sites_own_address_answers(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    let ask = || tool.request("tools/list", json!({}));
    assert_eq!(ask().header("origin", SITE).await.status(), 200);
    for (name, value) in [
        ("origin", "https://evil.example"),
        ("origin", "null"),
        ("origin", "http://localhost.evil.example"),
        ("origin", "http://localhost:8080"),
        ("host", "evil.example"),
        ("host", "localhost:9999"),
        ("host", "127.0.0.1"),
    ] {
        assert_eq!(ask().header(name, value).await.status(), 403, "{name} {value}");
    }
    // The answer is the same for whoever isn't signed in.
    let stranger = app
        .post("/mcp")
        .json(json!({}))
        .header("origin", "https://evil.example");
    assert_eq!(stranger.await.status(), 403);
}

/// A token in an address would be in every log on the way.
#[laravel::test]
async fn a_token_counts_only_in_its_header(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "access_token": tool.access });
    let address = format!("/mcp?access_token={}", tool.access);
    let response = app
        .post(&address)
        .json(body)
        .header("mcp-protocol-version", "2025-11-25")
        .await;
    assert_eq!(response.status(), 401);
    let expired = app.post("/mcp").json(json!({})).token("componentor_access_0").await;
    assert_eq!(expired.status(), 401);
    expired.assert_header_contains("www-authenticate", "error=\"invalid_token\"");
    // It opens nothing but the MCP server, for which it was made, and the browser's session doesn't open that.
    let api = app.get("/api/v1/content/page").token(&tool.access).await;
    assert_eq!(api.status(), 401);
    let request = app.post("/mcp").json(json!({})).header("sec-fetch-site", "same-origin");
    assert_eq!(ann.send(request).await.status(), 401);
}

/// Strangers can register tools. There are never many that nobody connected.
#[laravel::test]
async fn registrations_dont_fill_the_database(app: Application) {
    app.freeze_second();
    shelf(&app);
    for wrong in [
        json!({ "client_name": "X" }),
        json!({ "redirect_uris": [] }),
        json!({ "redirect_uris": ["http://evil.example/", "app://back", "javascript:x"] }),
        json!({ "redirect_uris": vec![EVIL; 21] }),
        json!([]),
    ] {
        assert_eq!(app.post("/oauth/register").json(wrong).await.status(), 400);
    }
    let response = app
        .post("/oauth/register")
        .json(json!({
            "client_name": "Old", "redirect_uris": [BACK, "app://back"],
            "token_endpoint_auth_method": "client_secret_post",
        }))
        .await;
    let json = response.json();
    // What it can't have, it isn't told that it has.
    assert_eq!(json["token_endpoint_auth_method"], "none");
    assert_eq!(json["redirect_uris"], json!([BACK]));
    let used = json["client_id"].as_str().unwrap().to_owned();
    for _ in 0..5 {
        register(&app, "Many", &[BACK]).await;
    }
    let one_more = app
        .post("/oauth/register")
        .json(json!({ "redirect_uris": [BACK] }))
        .await;
    assert_eq!(one_more.status(), 429);
    one_more.assert_header_present("retry-after");

    let mut ann = ann(&app).await;
    let code = allow(&mut ann, &[("client_id", Some(&used))], &USUAL).await;
    let (_, tokens) = exchange(&app, &code, &[("client_id", &used)]).await;
    app.travel(24.hours());
    app.tick("connections:clean-up").await.unwrap();
    // Only the one that someone connected.
    let left: Vec<String> = db::table("connected_clients").pluck("client_id").await.unwrap();
    assert_eq!(left, std::slice::from_ref(&used));
    let refreshed = refresh(&app, tokens["refresh_token"].as_str().unwrap(), &used).await;
    assert_eq!(refreshed.0, 200);

    app.travel((90 * 24).hours());
    app.tick("connections:clean-up").await.unwrap();
    app.tick("connections:clean-up").await.unwrap();
    assert_eq!(count("connected_clients").await, 0);
}

/// From many addresses, a stranger can only push out other registrations that nobody has used.
#[laravel::test]
async fn the_oldest_registration_makes_room(app: Application) {
    let rows: Vec<_> = (0..limits::MOST_UNUSED_CLIENTS)
        .map(|number| {
            values! {
                id: laravel::str::uuid7(), client_hash: format!("{number}"), client_id: "x", kind: "registered",
                name: "", redirect_uris: "[]", created_at: componentor_accounts::session::now(),
            }
        })
        .collect();
    for rows in rows.chunks(100) {
        db::table("connected_clients").insert(rows.to_vec()).await.unwrap();
    }
    let new = register(&app, "New", &[BACK]).await;
    assert_eq!(count("connected_clients").await, limits::MOST_UNUSED_CLIENTS);
    let there = db::table("connected_clients").filter(col("client_id").eq(new));
    assert_eq!(there.count().await.unwrap(), 1);
}

#[laravel::test]
async fn calls_and_fetches_have_limits(app: Application) {
    app.freeze_second();
    let shelf = shelf(&app);
    let mut ann = ann(&app).await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    let connection = only_connection().await;
    let before = limits::CALL.tries - 1;
    tries::have_been(limits::CALL, Who::Person(connection), before)
        .await
        .unwrap();
    assert_eq!(tool.request("tools/list", json!({})).await.status(), 200);
    let response = tool.request("tools/list", json!({})).await;
    assert_eq!(response.status(), 429);
    response.assert_header("retry-after", "300");

    let asked = shelf.asked();
    let mut last = 0;
    for number in 0..=limits::FETCH_DOCUMENT.tries {
        let client = format!("https://nobody.example/{number}");
        let page = arrive(&mut ann, &[("client_id", Some(&client))]).await;
        last = ann.get(&page).await.status().as_u16();
    }
    assert_eq!(last, 429);
    assert_eq!(shelf.asked() - asked, limits::FETCH_DOCUMENT.tries as usize - 1);
}

/// People see what is connected, change it, and end it at once.
#[laravel::test]
async fn the_settings_show_and_end_connections(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let anns = Tool::connect(&mut ann, &USUAL).await;
    let anns_id = only_connection().await;
    let bos = Tool::connect(&mut bo, &USUAL).await;
    let bos_id = connections::list(Some(id_of(&app, BO.1).await)).await.unwrap()[0].id;
    let list = "/dashboard/settings/connections";
    ann.get("/dashboard/settings").await.assert_redirect_to(list);
    ann.get(list)
        .await
        .assert_see(MCP)
        // As `claude mcp add --help` and `claude mcp login --help` say it, for every folder and not only this one.
        .assert_see("claude mcp add --scope user --transport http my-site ")
        .assert_see("claude mcp login my-site")
        .assert_see("from claude.ai")
        .assert_see("reads, writes drafts")
        .assert_see("Claude, for Bo");
    bo.get(list)
        .await
        .assert_see("Your connections")
        .assert_dont_see("Claude, for")
        .assert_dont_see("ai-publishing");

    // Only the person it acts for decides what it may do, and nobody but them and an administrator ends it.
    let theirs = |id| format!("{list}/{id}");
    ann.get(&theirs(bos_id)).await.assert_status(404);
    ann.post(&format!("{}/rights", theirs(bos_id)), &EVERYTHING)
        .await
        .assert_status(404);
    ann.post(&format!("{}/renew", theirs(bos_id)), &[])
        .await
        .assert_status(404);
    bo.post(&format!("{}/end", theirs(anns_id)), &[])
        .await
        .assert_status(403);
    assert!(anns.works().await);

    ann.post(&format!("{}/rights", theirs(anns_id)), &[("trash", "on")])
        .await
        .assert_redirect_to(theirs(anns_id));
    let error = anns.refused("find_content", json!({ "type": "page" })).await;
    assert!(error.contains("Claude wasn't given permission"), "{error}");

    ann.post(&format!("{}/end", theirs(bos_id)), &[])
        .await
        .assert_redirect_to(list);
    assert!(!bos.works().await && anns.works().await);
    assert_eq!(refresh(&app, &bos.refresh, CLAUDE).await.0, 400);
    // The tool can say goodbye itself. Whether there was such a token isn't told.
    for token in [anns.access.as_str(), "componentor_access_0"] {
        assert_eq!(app.post("/oauth/revoke").form([("token", token)]).await.status(), 200);
    }
    assert!(!anns.works().await);
    assert_eq!(
        (logged("connection_changed").await, logged("connection_ended").await),
        (1, 2)
    );
}

/// The switches that someone can't use are only for show. What is sent is checked again.
#[laravel::test]
async fn nobody_gives_a_tool_what_they_cant(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let page = arrive(&mut bo, &[]).await;
    bo.get(&page)
        .await
        .assert_see("Only an administrator can allow this.")
        .assert_see("This site doesn’t let AI tools publish.");
    bo.post(&page, &EVERYTHING).await;
    let given = db::table("connections")
        .first::<connections::Connection>()
        .await
        .unwrap()
        .unwrap()
        .may();
    assert!(given.read && given.write && given.trash && !given.types && !given.publish);

    // The site's own switch takes the right to change the site, and a fresh check.
    let switch = "/dashboard/settings/ai-publishing";
    bo.post(switch, &[("allowed", "on")]).await.assert_status(403);
    app.travel(11.minutes());
    ann.post(switch, &[("allowed", "on")])
        .await
        .assert_redirect_to("/dashboard/confirm?next=/dashboard/settings/connections");
    ann.use_passkey("/dashboard/confirm", &[]).await;
    ann.post(switch, &[("allowed", "on")]).await;
    assert!(app::site::ai_may_publish().await.unwrap());
    ann.post(switch, &[]).await;
    assert!(!app::site::ai_may_publish().await.unwrap());
    assert_eq!(
        (logged("ai_publishing_on").await, logged("ai_publishing_off").await),
        (1, 1)
    );
}

/// Without HTTPS, everyone on the way could read the tokens.
#[laravel::test]
async fn a_site_without_https_connects_nothing(_app: Application) {
    let app = app::testing::configure()
        .with_env("APP_URL", "http://example.com")
        .create();
    for path in [
        "/.well-known/oauth-protected-resource",
        "/.well-known/oauth-authorization-server",
    ] {
        assert_eq!(app.get(path).header("host", "example.com").await.status(), 404);
    }
    let body = json!({ "redirect_uris": [BACK] });
    assert_eq!(app.post("/oauth/register").json(body).await.status(), 404);
    assert_eq!(app.post("/mcp").json(json!({})).await.status(), 404);
}

/// Nothing of what a removed person connected is left.
#[laravel::test]
async fn a_removed_person_has_no_connections(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let tool = Tool::connect(&mut bo, &USUAL).await;
    let entry = tool
        .call("create_content", json!({ "type": "page", "title": "New" }))
        .await;
    tool.call("get_preview", json!({ "id": entry["id"] })).await;
    let waiting = allow(&mut bo, &[], &USUAL).await;
    let id = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{id}/remove"), &[]).await;
    assert!(!tool.works().await);
    assert_eq!(refresh(&app, &tool.refresh, CLAUDE).await.0, 400);
    assert_eq!(exchange(&app, &waiting, &[]).await.0, 400);
    assert_eq!((count("connections").await, count("connection_tokens").await), (0, 0));
    assert_eq!(links_left(links::Purpose::Preview).await, 0);
}
