//! Invitations, roles and taking people off the site.

use app::people::links::{self, Purpose};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::Actor;
use componentor_core::access::roles;
use componentor_core::access::users::{self, NewUser};
use componentor_core::ports::Storage as _;
use componentor_store_laravel::LaravelStore;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

use crate::support::*;

#[laravel::test]
async fn an_invitation_makes_one_user_with_its_role(app: Application) {
    let mut ann = ann(&app).await;
    let link = ann.invite(" BO@example.com", "editor").await;
    // It's shown once.
    ann.get("/dashboard/users")
        .await
        .assert_see(BO.1)
        .assert_dont_see("id=\"link\"");

    let mut bo = Browser::new(&app).await;
    // A look uses nothing up, and says what they're accepting.
    bo.open(&link).await;
    bo.get("/dashboard/invitation")
        .await
        .assert_see("You’re invited to The Shop")
        .assert_see("Editor")
        .assert_see(BO.1);
    bo.accept(&link, "Bo")
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    assert_eq!(bo.who().await.as_deref(), Some("Bo"));
    assert_eq!(
        (logged("user_invited").await, logged("invitation_accepted").await),
        (1, 1)
    );

    let mut second = Browser::new(&app).await;
    second.open(&link).await;
    second
        .get("/dashboard/invitation")
        .await
        .assert_status(410)
        .assert_dont_see("<form");
    assert_eq!((count("users").await, count("people").await), (2, 2));
}

#[laravel::test]
async fn an_invitation_ends_by_time_by_hand_and_by_a_new_one(app: Application) {
    app.freeze_second();
    let mut ann = ann(&app).await;
    let over = async |link: &str| {
        let mut someone = Browser::new(&app).await;
        someone.open(link).await;
        someone.get("/dashboard/invitation").await.status() == 410
    };
    let first = ann.invite(BO.1, "editor").await;
    let second = ann.invite(BO.1, "author").await;
    assert!(over(&first).await && !over(&second).await);
    let id = links::list(Purpose::Invitation).await.unwrap()[0].id;
    ann.post(&format!("/dashboard/users/invitations/{id}/cancel"), &[])
        .await;
    assert!(over(&second).await);
    assert_eq!(logged("invitation_cancelled").await, 1);

    let third = ann.invite(BO.1, "editor").await;
    app.travel((7 * 24 * 60 * 60 - 1).seconds());
    assert!(!over(&third).await);
    app.travel(1.second());
    assert!(over(&third).await);
    app.tick("links:clean-up").await.unwrap();
    assert_eq!(count("links").await, 0);
}

#[laravel::test]
async fn an_invitation_ends_when_its_sender_may_not_give_the_role(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "administrator").await;
    let to_be = bo.invite("cy@example.com", "administrator").await;
    // Someone who has the page open already gets no further either.
    let mut cy = Browser::new(&app).await;
    cy.open(&to_be).await;
    let options = cy.ask("/dashboard/invitation/passkey", &[("name", "Cy")]).await;
    let reply = cy.device.make(&options).to_string();
    let bos = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{bos}/role"), &[("role", "editor")])
        .await
        .assert_redirect_to("/dashboard/users");
    cy.post("/dashboard/invitation", &[("name", "Cy"), ("reply", &reply)])
        .await
        .assert_status(410);
    // The page says why, and isn't only shown again.
    let answer = cy.ask("/dashboard/invitation/passkey", &[("name", "Cy")]).await;
    assert!(
        answer["problem"].as_str().unwrap().contains("Ask for a new one"),
        "{answer}"
    );
    assert_eq!(count("users").await, 2);
}

#[laravel::test]
async fn a_user_is_invited_only_once_and_not_without_end(app: Application) {
    let mut ann = ann(&app).await;
    let invite = "/dashboard/users/invite";
    ann.post(invite, &[("email", ANN.1), ("role", "editor")])
        .await
        .assert_status(422)
        .assert_see("is a user already");
    ann.post(invite, &[("email", "x"), ("role", "editor")])
        .await
        .assert_status(422);
    ann.post(invite, &[("email", BO.1), ("role", "king")])
        .await
        .assert_status(422)
        .assert_see("Choose a role");
    for number in 0..10 {
        ann.invite(&format!("{number}@example.com"), "author").await;
    }
    ann.post(invite, &[("email", BO.1), ("role", "editor")])
        .await
        .assert_status(429);
}

#[laravel::test]
async fn only_administrators_reach_the_users(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let (anns, bos) = (id_of(&app, ANN.1).await, id_of(&app, BO.1).await);
    ann.invite("cy@example.com", "author").await;
    let invitation = links::list(Purpose::Invitation).await.unwrap()[0].id;

    bo.get("/dashboard")
        .await
        .assert_ok()
        .assert_dont_see("/dashboard/users");
    for path in [
        "/dashboard/users".to_owned(),
        "/dashboard/users/invite".to_owned(),
        format!("/dashboard/users/{anns}"),
    ] {
        bo.get(&path).await.assert_status(403);
    }
    bo.post(
        "/dashboard/users/invite",
        &[("email", "dy@example.com"), ("role", "editor")],
    )
    .await
    .assert_status(403);
    bo.post(&format!("/dashboard/users/{bos}/role"), &[("role", "administrator")])
        .await
        .assert_status(403);
    bo.post(&format!("/dashboard/users/{anns}/remove"), &[])
        .await
        .assert_status(403);
    bo.post(&format!("/dashboard/users/invitations/{invitation}/cancel"), &[])
        .await;
    assert_eq!((count("users").await, links_left(Purpose::Invitation).await), (2, 1));
    assert_eq!((logged("role_changed").await, logged("user_removed").await), (0, 0));
}

/// What someone may do is asked at every request.
#[laravel::test]
async fn a_new_role_counts_at_once(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "administrator").await;
    bo.get("/dashboard/users").await.assert_ok();
    let bos = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{bos}/role"), &[("role", "author")])
        .await;
    bo.get("/dashboard/users").await.assert_status(403);
    assert_eq!(logged("role_changed").await, 1);
}

/// A page asks and saves in the background, and a browser that goes to another page drops the answers that are still on
/// their way. Several can be under way at once, all with the token from before. So none of them may bring a new one.
#[laravel::test]
async fn an_answer_that_never_arrives_after_a_new_role_signs_nobody_out(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let (bos, before) = (id_of(&app, BO.1).await, bo.cookie.clone());
    for role in ["administrator", "editor"] {
        ann.post(&format!("/dashboard/users/{bos}/role"), &[("role", role)])
            .await
            .assert_redirect_to("/dashboard/users");
        let save = app.post("/api/v1/content/post").json(json!({ "title": "Mine" }));
        for lost in [
            app.get("/dashboard").header("x-by-itself", "1"),
            save.header("sec-fetch-site", "same-origin"),
            app.get("/dashboard/profile"),
        ] {
            let status = bo.send(lost).await.status();
            assert!(status.is_success(), "{status}");
            bo.cookie.clone_from(&before);
        }
        assert_eq!(bo.who().await.as_deref(), Some(BO.0), "{role}");
    }
}

#[laravel::test]
async fn a_removed_user_is_out_everywhere_and_can_be_invited_again(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "administrator").await;
    let mut phone = bo.another();
    phone.sign_in().await;
    bo.invite("cy@example.com", "author").await;
    let bos = id_of(&app, BO.1).await;
    let mut unsent = bo.another();
    let options = unsent.ask("/dashboard/sign-in/passkey", &[]).await;
    let reply = unsent.device.answer(&options).to_string();

    ann.post(&format!("/dashboard/users/{bos}/remove"), &[])
        .await
        .assert_redirect_to("/dashboard/users");
    assert_eq!((bo.who().await, phone.who().await), (None, None));
    unsent.post("/dashboard/sign-in", &[("reply", &reply)]).await;
    assert_eq!(unsent.who().await, None);
    assert_eq!(
        (count("people").await, count("passkeys").await, count("links").await),
        (1, 1, 0)
    );
    ann.get(&format!("/dashboard/users/{bos}")).await.assert_status(404);

    invited(&mut ann, BO, "editor").await;
}

#[laravel::test]
async fn the_last_administrator_stays(app: Application) {
    let mut ann = ann(&app).await;
    invited(&mut ann, BO, "editor").await;
    let anns = id_of(&app, ANN.1).await;
    let page = format!("/dashboard/users/{anns}");
    ann.post(&format!("{page}/role"), &[("role", "editor")])
        .await
        .assert_redirect_to(&page);
    ann.get(&page).await.assert_see("this is the only one");
    ann.post(&format!("{page}/remove"), &[]).await.assert_redirect_to(&page);
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    ann.get("/dashboard/users").await.assert_ok();
}

/// Two administrators, on two copies of the server, each take the role from the other or themselves.
#[tokio::test(flavor = "multi_thread")]
async fn two_administrators_can_not_leave_the_site_without_one() {
    for (own, what, form) in [
        (false, "remove", vec![]),
        (false, "role", vec![("role", "editor")]),
        (true, "role", vec![("role", "editor")]),
        (true, "remove", vec![]),
    ] {
        with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
            let mut ann = ann(one).await;
            let mut bo = invited(&mut ann, BO, "administrator").await;
            bo.app = two;
            let (anns, bos) = (id_of(one, ANN.1).await, id_of(one, BO.1).await);
            let (by_ann, by_bo) = if own { (anns, bos) } else { (bos, anns) };
            let paths = [by_ann, by_bo].map(|user| format!("/dashboard/users/{user}/{what}"));
            let answers = tokio::join!(ann.post(&paths[0], &form), bo.post(&paths[1], &form));
            for answer in [&answers.0, &answers.1] {
                assert!(answer.status().as_u16() < 500, "{what}: {}", answer.text());
            }
            let left = one
                .scope(async || app::people::list().await)
                .await
                .unwrap()
                .into_iter()
                .filter(|user| user.role.as_deref() == Some("administrator"))
                .count();
            assert_eq!(left, 1, "{what}, own: {own}");
        })
        .await
        .unwrap();
    }
}

#[laravel::test]
async fn a_long_list_of_users_has_pages(app: Application) {
    let mut ann = ann(&app).await;
    let storage = LaravelStore::new();
    let role = roles::find(&storage, "author").await.unwrap().id;
    for number in 0..60 {
        let mut changes = app::changes::by(Actor::system()).unwrap();
        let (name, email) = (format!("User {number:02}"), format!("user{number}@example.com"));
        let new = NewUser {
            id: app::changes::new_id().unwrap(),
            name: &name,
            email: &email,
        };
        users::add(&storage, &mut changes, new, role).await.unwrap();
        storage.apply(&changes.build()).await.unwrap();
    }
    let first = ann.get("/dashboard/users").await;
    first.assert_see("User 48").assert_dont_see("User 49");
    let second = ann.get("/dashboard/users?page=2").await;
    second
        .assert_see("User 49")
        .assert_see("User 59")
        .assert_dont_see("User 48");
    for odd in ["0", "99", "-1", "x"] {
        ann.get(&format!("/dashboard/users?page={odd}")).await.assert_ok();
    }
}
