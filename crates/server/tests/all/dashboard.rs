//! Signing in, and what someone decides about themselves.

use app::people::links::{About, Purpose, make};
use componentor_accounts::testing::pages::{assert_strangers_store_nothing, sent_cookie};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

use crate::support::*;

/// Every page behind the sign-in.
const PAGES: [&str; 9] = [
    "/dashboard",
    "/dashboard/content/post",
    "/dashboard/content/page",
    "/dashboard/users",
    "/dashboard/users/invite",
    "/dashboard/profile",
    "/dashboard/profile/codes",
    "/dashboard/profile/password",
    "/dashboard/profile/passkeys/new",
];

#[laravel::test]
async fn nobody_gets_in_without_signing_in(app: Application) {
    let ann = ann(&app).await;
    let mut stranger = Browser::new(&app).await;
    for page in PAGES {
        let to = if page == "/dashboard" {
            "/dashboard/sign-in".to_owned()
        } else {
            format!("/dashboard/sign-in?next={page}")
        };
        stranger.get(page).await.assert_redirect_to(&to);
    }
    let user = id_of(&app, ANN.1).await;
    for path in [
        "/dashboard/content/post".to_owned(),
        "/dashboard/content/post/new".to_owned(),
        format!("/dashboard/entries/{user}/publish"),
        format!("/dashboard/entries/{user}/undo"),
        "/dashboard/users/invite".to_owned(),
        format!("/dashboard/users/{user}/role"),
        format!("/dashboard/users/{user}/remove"),
        format!("/dashboard/users/invitations/{user}/cancel"),
        "/dashboard/profile/name".to_owned(),
        "/dashboard/profile/look".to_owned(),
        "/dashboard/profile/codes".to_owned(),
        "/dashboard/profile/passkeys".to_owned(),
        format!("/dashboard/profile/passkeys/{user}/remove"),
        "/dashboard/profile/sessions".to_owned(),
        "/dashboard/confirm".to_owned(),
        "/dashboard/confirm/code".to_owned(),
        "/dashboard/confirm/password".to_owned(),
        "/dashboard/profile/password".to_owned(),
        "/dashboard/profile/password/remove".to_owned(),
    ] {
        stranger.post(&path, &[]).await.assert_redirect_to("/dashboard/sign-in");
    }
    drop(ann);
}

#[laravel::test]
async fn every_page_is_private_and_runs_only_our_own_files(app: Application) {
    let mut ann = ann(&app).await;
    let user = id_of(&app, ANN.1).await;
    let own = format!("/dashboard/users/{user}");
    let mut stranger = Browser::new(&app).await;
    let mut pages = vec![
        stranger.get("/dashboard/sign-in").await,
        stranger.get("/dashboard/sign-in/code").await,
        stranger.get("/dashboard/invitation").await,
    ];
    for path in PAGES.into_iter().chain([own.as_str()]) {
        let page = ann.get(path).await;
        page.assert_ok();
        pages.push(page);
    }
    for page in pages {
        page.assert_header("cache-control", "no-store")
            .assert_header("x-frame-options", "DENY")
            .assert_header_contains("content-security-policy", "default-src 'self'")
            .assert_see("<meta name=\"robots\" content=\"noindex\">")
            // The policy blocks these, so markup must not rely on them.
            .assert_dont_see(" style=")
            .assert_dont_see("<style")
            .assert_dont_see("<script>")
            .assert_dont_see(" onclick=");
    }
}

#[laravel::test]
async fn the_cookie_is_strict_and_not_the_one_of_componentor_com(app: Application) {
    let ann = ann(&app).await;
    let mut later = ann.another();
    let options = later.ask("/dashboard/sign-in/passkey", &[]).await;
    let reply = later.device.answer(&options).to_string();
    let signed_in = later.post("/dashboard/sign-in", &[("reply", &reply)]).await;
    let cookie = sent_cookie(&signed_in).unwrap();
    assert!(cookie.starts_with("componentor_site_session="), "{cookie}");
    for part in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=86400"] {
        assert!(cookie.contains(part), "{cookie}");
    }
}

/// The rest of the site stays without a session, so that it can be cached.
#[laravel::test]
async fn the_site_itself_has_no_session(app: Application) {
    for path in ["/", "/no-such-page", "/dashboard/parts.css", "/dashboard/passkeys.js"] {
        app.get(path).await.assert_header_missing("set-cookie");
    }
}

#[laravel::test]
async fn a_form_on_another_site_changes_nothing(app: Application) {
    let mut ann = ann(&app).await;
    let request = app
        .post("/dashboard/profile/name")
        .header("sec-fetch-site", "cross-site")
        .header("origin", "https://evil.example")
        .form([("name", "Evil")]);
    let answer = ann.send(request).await;
    assert!(answer.status().as_u16() >= 400, "{}", answer.status());
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
}

#[laravel::test]
async fn signing_in_leads_back_but_never_to_another_site(app: Application) {
    let ann = ann(&app).await;
    for (next, to) in [
        ("/dashboard/users", "/dashboard/users"),
        ("//evil.example", "/dashboard"),
        ("https://evil.example", "/dashboard"),
        ("/\\evil.example", "/dashboard"),
    ] {
        ann.another()
            .use_passkey("/dashboard/sign-in", &[("next", next)])
            .await
            .assert_redirect_to(to);
    }
}

#[laravel::test]
async fn a_strange_passkey_signs_nobody_in(app: Application) {
    let ann = ann(&app).await;
    let mut framed = ann.another();
    framed.device.framed = true;
    framed
        .use_passkey("/dashboard/sign-in", &[])
        .await
        .assert_redirect_to("/dashboard/sign-in");
    assert_eq!(framed.who().await, None);
    // An answer to one question is no answer to the other.
    let mut confused = ann.another();
    let options = confused.ask("/dashboard/sign-in/passkey", &[]).await;
    let reply = confused.device.answer(&options).to_string();
    confused.sign_in().await;
    confused.ask("/dashboard/sign-in/passkey", &[]).await;
    confused.post("/dashboard/confirm", &[("reply", &reply)]).await;
    assert_eq!(logged("confirmed").await, 0);
}

#[laravel::test]
async fn signing_out_ends_the_session(app: Application) {
    let mut ann = ann(&app).await;
    let cookie = ann.cookie.clone();
    ann.post("/dashboard/sign-out", &[])
        .await
        .assert_redirect_to("/dashboard/sign-in");
    ann.cookie = cookie;
    assert_eq!(ann.who().await, None);
}

/// The codes on the page.
pub async fn save_codes(browser: &mut Browser<'_>) -> Vec<String> {
    let page = browser.get("/dashboard/profile/codes").await.text();
    let list = page.split("<ul class=\"codes\"").nth(1).unwrap();
    let list = list.split("</ul>").next().unwrap();
    let codes: Vec<String> = list
        .split("<li>")
        .skip(1)
        .map(|item| item.split('<').next().unwrap().to_owned())
        .collect();
    browser
        .post("/dashboard/profile/codes", &[("code", &codes[3])])
        .await
        .assert_redirect_to("/dashboard");
    codes
}

#[laravel::test]
async fn a_recovery_code_lets_someone_in_once(app: Application) {
    let mut ann = ann(&app).await;
    ann.get("/dashboard").await.assert_see("You have no recovery codes");
    ann.post("/dashboard/profile/codes", &[("code", "wrong")]).await;
    assert_eq!(count("recovery_codes").await, 0);
    let codes = save_codes(&mut ann).await;
    assert_eq!((codes.len(), count("recovery_codes").await), (10, 10));

    let mut lost = Browser::new(&app).await;
    let with = async |lost: &mut Browser<'_>, email: &str, code: &str| {
        lost.post("/dashboard/sign-in/code", &[("email", email), ("code", code)])
            .await
    };
    // The same answer whether the address is known or not.
    for (email, code) in [
        (ANN.1, "aaaa-bbbb-cccc"),
        (BO.1, codes[0].as_str()),
        ("", ""),
        (ANN.1, ""),
    ] {
        with(&mut lost, email, code)
            .await
            .assert_redirect_to("/dashboard/sign-in/code?say=code-wrong");
        assert_eq!(lost.who().await, None);
    }
    with(&mut lost, " ANN@example.com ", &codes[0].to_uppercase())
        .await
        .assert_redirect_to("/dashboard/profile");
    assert_eq!(lost.who().await.as_deref(), Some("Ann Berg"));
    // They can add a new passkey at once.
    lost.make_passkey(
        "/dashboard/profile/passkeys/ask",
        "/dashboard/profile/passkeys",
        &[("name", "New")],
    )
    .await
    .assert_redirect_to("/dashboard/profile");
    assert_eq!(count("passkeys").await, 2);

    let mut again = Browser::new(&app).await;
    with(&mut again, ANN.1, &codes[0]).await;
    assert_eq!(again.who().await, None);
}

/// Only the address that tries has to wait, or a stranger could keep someone out.
#[laravel::test]
async fn wrong_recovery_codes_do_not_lock_out_their_owner(app: Application) {
    let mut ann = ann(&app).await;
    let codes = save_codes(&mut ann).await;
    let mut stranger = Browser::new(&app).await;
    stranger.ip = [203, 0, 113, 9].into();
    let wrong = [("email", ANN.1), ("code", "aaaa-bbbb-cccc")];
    for _ in 0..20 {
        stranger
            .post("/dashboard/sign-in/code", &wrong)
            .await
            .assert_status(303);
    }
    stranger
        .post("/dashboard/sign-in/code", &wrong)
        .await
        .assert_status(429);
    let mut owner = Browser::new(&app).await;
    owner
        .post("/dashboard/sign-in/code", &[("email", ANN.1), ("code", &codes[0])])
        .await
        .assert_redirect_to("/dashboard/profile");
}

#[laravel::test]
async fn a_link_from_the_server_signs_in_once_and_for_15_minutes(app: Application) {
    app.freeze_second();
    ann(&app).await;
    let person = Some(id_of(&app, ANN.1).await);
    let new = async || {
        let about = About {
            person,
            ..About::default()
        };
        make(Purpose::SignIn, about).await.unwrap().1
    };
    let link = new().await;
    let (mut lost, mut thief) = (Browser::new(&app).await, Browser::new(&app).await);
    // Looking at it uses nothing up and signs nobody in, as when a chat program shows a preview.
    for browser in [&mut lost, &mut thief] {
        browser.open(&link).await.assert_redirect_to("/dashboard/sign-in/link");
        browser
            .get("/dashboard/sign-in/link")
            .await
            .assert_see("Sign in as Ann Berg");
        assert_eq!(browser.who().await, None);
    }
    lost.post("/dashboard/sign-in/link", &[])
        .await
        .assert_redirect_to("/dashboard");
    assert_eq!(lost.who().await.as_deref(), Some("Ann Berg"));
    thief
        .post("/dashboard/sign-in/link", &[])
        .await
        .assert_redirect_to("/dashboard/sign-in");
    assert_eq!(thief.who().await, None);

    let link = new().await;
    let mut late = Browser::new(&app).await;
    late.open(&link).await;
    app.travel(15.minutes());
    late.post("/dashboard/sign-in/link", &[]).await;
    assert_eq!(late.who().await, None);
}

/// The message is in the language of the page around it, which is the person's and not the browser's.
#[laravel::test]
async fn signing_in_is_said_in_the_language_of_the_person(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    let user = id_of(&app, ANN.1).await;
    for (language, says) in [
        ("en", "You’re signed in. If you’ve forgotten your password"),
        ("nb", "Du er logget inn"),
    ] {
        ann.post("/dashboard/profile/look", &[("language", language), ("theme", "dark")])
            .await;
        let about = About {
            person: Some(user),
            ..About::default()
        };
        let link = make(Purpose::SignIn, about).await.unwrap().1;
        let mut browser = Browser::new(&app).await;
        browser.open(&link).await;
        // A browser in the other language.
        let theirs = if language == "en" { "nb-NO,nb;q=0.9" } else { "en" };
        let send = app.post("/dashboard/sign-in/link").header("accept-language", theirs);
        let there = browser.send(send).await;
        there.assert_redirect_to("/dashboard/profile/password");
        let shown = app.get("/dashboard/profile/password").header("accept-language", theirs);
        let page = browser.send(shown).await;
        page.assert_see(says)
            .assert_see_html(&format!("<html lang=\"{language}\""));
    }
}

#[laravel::test]
async fn the_login_command_makes_a_link_for_users_only(app: Application) {
    app.command("login").await.assert_failed();
    let mut ann = ann(&app).await;
    app.command("login").await.assert_successful();
    app.command("login ANN@example.com").await.assert_successful();
    app.command("login bo@example.com").await.assert_failed();
    assert_eq!(
        (links_left(Purpose::SignIn).await, logged("sign_in_link_made").await),
        (2, 2)
    );
    // With two administrators it doesn't guess.
    invited(&mut ann, BO, "administrator").await;
    app.command("login").await.assert_failed();
}

#[laravel::test]
async fn changes_that_matter_need_a_fresh_check(app: Application) {
    app.freeze_second();
    let mut ann = ann(&app).await;
    let codes = save_codes(&mut ann).await;
    let user = id_of(&app, ANN.1).await;
    app.travel(10.minutes());
    for page in [
        "/dashboard/users/invite".to_owned(),
        "/dashboard/profile/passkeys/new".to_owned(),
        "/dashboard/profile/codes".to_owned(),
        format!("/dashboard/users/{user}"),
    ] {
        ann.get(&page)
            .await
            .assert_redirect_to(format!("/dashboard/confirm?next={page}"));
    }
    ann.post("/dashboard/users/invite", &[("email", BO.1), ("role", "editor")])
        .await
        .assert_redirect_to("/dashboard/confirm?next=/dashboard/users/invite");
    ann.post(&format!("/dashboard/users/{user}/role"), &[("role", "editor")])
        .await
        .assert_status(303);
    assert_eq!((count("links").await, logged("role_changed").await), (0, 0));

    ann.use_passkey("/dashboard/confirm", &[("next", "/dashboard/users/invite")])
        .await
        .assert_redirect_to("/dashboard/users/invite");
    ann.get("/dashboard/users/invite").await.assert_ok();
    app.travel(10.minutes());
    ann.post(
        "/dashboard/confirm/code",
        &[("code", &codes[1]), ("next", "/dashboard/users/invite")],
    )
    .await
    .assert_redirect_to("/dashboard/users/invite");
    ann.get("/dashboard/users/invite").await.assert_ok();
    assert_eq!(logged("confirmed").await, 2);
}

#[laravel::test]
async fn the_last_passkey_stays(app: Application) {
    let mut ann = ann(&app).await;
    let ids = async || -> Vec<laravel::str::Uuid> { db::table("passkeys").pluck("id").await.unwrap() };
    let first = ids().await[0];
    let remove = format!("/dashboard/profile/passkeys/{first}/remove");
    ann.post(&remove, &[]).await.assert_redirect_to("/dashboard/profile");
    ann.get("/dashboard/profile")
        .await
        .assert_see("That’s your only way in");
    assert_eq!(count("passkeys").await, 1);
    ann.make_passkey(
        "/dashboard/profile/passkeys/ask",
        "/dashboard/profile/passkeys",
        &[("name", "")],
    )
    .await;
    ann.post(&remove, &[]).await;
    assert_eq!(count("passkeys").await, 1);
    assert_ne!(ids().await[0], first);

    // Nor anyone else's.
    let mut bo = invited(&mut ann, BO, "editor").await;
    let anns = ids().await[0];
    bo.post(&format!("/dashboard/profile/passkeys/{anns}/remove"), &[])
        .await;
    assert_eq!(count("passkeys").await, 2);
}

#[laravel::test]
async fn a_name_and_a_look_are_kept(app: Application) {
    let mut ann = ann(&app).await;
    ann.post("/dashboard/profile/name", &[("name", "  Ann   <b>Lie</b> ")])
        .await;
    ann.get("/dashboard/profile")
        .await
        .assert_see_html("Ann &lt;b&gt;Lie&lt;")
        .assert_dont_see_html("<b>Lie");
    ann.post("/dashboard/profile/name", &[("name", " ")]).await;
    ann.get("/dashboard/profile").await.assert_see("Write a name");
    ann.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "dark")])
        .await;
    ann.get("/dashboard")
        .await
        .assert_see("<html lang=\"nb\" data-theme=\"dark\">");
    ann.post("/dashboard/profile/look", &[("language", "\">"), ("theme", "\">")])
        .await;
    ann.get("/dashboard").await.assert_see("data-theme=\"system\"");
}

#[laravel::test]
async fn other_browsers_can_be_signed_out(app: Application) {
    let mut ann = ann(&app).await;
    let (mut second, mut third) = (ann.another(), ann.another());
    second.sign_in().await;
    third.sign_in().await;
    ann.post("/dashboard/profile/sessions", &[]).await;
    assert_eq!((second.who().await, third.who().await), (None, None));
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));

    let mut fourth = ann.another();
    fourth.sign_in().await;
    let page = ann.get("/dashboard/profile").await.text();
    let end = page.split("/dashboard/profile/sessions/").nth(1).unwrap();
    let end = end.split('"').next().unwrap();
    ann.post(&format!("/dashboard/profile/sessions/{end}"), &[]).await;
    assert_eq!(fourth.who().await, None);
}

/// The page they asked for comes back with the form.
#[laravel::test]
async fn the_page_someone_asked_for_waits_for_them(app: Application) {
    let mut ann = ann(&app).await;
    let mut other = ann.another();
    let field = |page: &str| format!(r#"name="next" value="{page}""#);
    let page = other.get("/dashboard/sign-in?next=/dashboard/profile").await;
    page.assert_see_html(&field("/dashboard/profile"));
    let page = other.get("/dashboard/sign-in?next=//evil.example").await;
    page.assert_dont_see_html("evil");
    app.travel(11.minutes());
    let page = ann.get("/dashboard/confirm?next=/dashboard/users/invite").await;
    page.assert_see_html(&field("/dashboard/users/invite"));
    let page = ann.get("/dashboard/confirm?next=https://evil.example").await;
    page.assert_dont_see_html("evil").assert_see_html(&field("/dashboard"));
}

/// Asking for a passkey needs a session, and so does what an AI tool asks for while someone signs in. Both have a
/// limit for each address.
#[laravel::test]
async fn no_request_of_a_stranger_leaves_a_session_behind(app: Application) {
    let may = ["/dashboard/sign-in/passkey", "/oauth/authorize"];
    assert_strangers_store_nothing(&app, &may).await;
    app.command("setup --title Shop --name Ann --email ann@example.com")
        .await
        .assert_successful();
    db::table("rate_limits").delete().await.unwrap();
    assert_strangers_store_nothing(&app, &may).await;
}

/// The message comes along in the address, in the visitor's language, and only those on the list.
#[laravel::test]
async fn a_stranger_is_told_what_went_wrong_without_a_session(app: Application) {
    let mut ann = ann(&app).await;
    for (path, english, norwegian) in [
        (
            "/dashboard/link",
            "That link doesn’t work any more",
            "Den lenken virker ikke lenger",
        ),
        (
            "/dashboard/sign-in/link",
            "That link has been used",
            "Den lenken er brukt",
        ),
        ("/dashboard/sign-in/code", "That didn’t match", "Det stemte ikke"),
        ("/dashboard/sign-in", "That took too long", "Det tok for lang tid"),
    ] {
        let mut stranger = Browser::new(&app).await;
        let answer = stranger.post(path, &[("code", "x")]).await;
        stranger.follow(&answer).await.assert_see(english);
        let page = answer.header("location").unwrap();
        app.get(page)
            .header("accept-language", "nb")
            .await
            .assert_see(norwegian);
        assert_eq!(stranger.cookie, None, "{path}");
        // Someone who is signed in hears only what happened to them.
        let next = page.split('?').next().unwrap();
        let asked = page.replace(next, "/dashboard");
        ann.get(&asked).await.assert_ok().assert_dont_see(english);
    }
    for made_up in ["pay-here", "%3Cb%3E", "signed-in-with-code"] {
        app.get(format!("/dashboard/sign-in?say={made_up}"))
            .await
            .assert_ok()
            .assert_dont_see("notice-danger")
            .assert_dont_see("pay-here");
    }
    assert_eq!(count("sessions").await, 1);
}

fn behind_a_proxy() -> Application {
    app::testing::configure()
        .with_env("TRUSTED_PROXIES", "10.0.0.0/8")
        .create()
}

/// Only an administrator whose own request came through a proxy is told. Strangers can send what a proxy sends, but
/// never in someone else's request, so they can't make this show.
#[laravel::test(app = behind_a_proxy)]
async fn an_administrator_is_told_about_a_proxy_that_is_not_trusted(app: Application) {
    const TITLE: &str = "Is there a proxy in front of this site?";
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let through = async |browser: &mut Browser<'_>, proxy: [u8; 4]| {
        browser.ip = proxy.into();
        let request = app.get("/dashboard").header("x-forwarded-for", "203.0.113.99");
        browser.send(request).await
    };
    let mut stranger = Browser::new(&app).await;
    through(&mut stranger, [172, 18, 0, 2]).await;
    ann.get("/dashboard").await.assert_dont_see(TITLE);

    through(&mut ann, [172, 18, 0, 2])
        .await
        .assert_see(TITLE)
        .assert_see("172.18.0.2")
        .assert_see("change nothing")
        // What the header says is the sender's own word.
        .assert_dont_see("203.0.113.99");
    through(&mut bo, [172, 18, 0, 2])
        .await
        .assert_ok()
        .assert_dont_see(TITLE);
    through(&mut ann, [10, 1, 2, 3])
        .await
        .assert_ok()
        .assert_dont_see(TITLE);
}
