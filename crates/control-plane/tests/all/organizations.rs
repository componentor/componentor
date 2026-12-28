//! Organizations: making one, its members and their roles, the rule about two-factor sign-in, its site names, and
//! deleting it (record 0003, Decisions 13, 30, 31, 41, 44, 45 and 52).

use std::collections::BTreeMap;

use crate::support::authenticator::code;
use crate::support::organizations::{code_in, page_of, role_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::roles::Role;
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::time::ToSpan;
use serde_json::Value;

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action));
    entries.count().await.unwrap()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

#[track_caller]
fn assert_never_says(page: &TestResponse, text: &str) {
    assert!(!page.text().contains(text), "the page says {text:?}:\n{}", page.text());
}

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

/// The rows of every table that a request could change, except for sessions and the counted tries.
async fn everything() -> String {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
    format!("{rows:?}")
}

/// Ann's organization, with Bo in it.
struct Two<'a> {
    ann: Browser<'a>,
    bo: Browser<'a>,
    ann_id: Uuid,
    bo_id: Uuid,
    id: Uuid,
}

async fn two<'a>(app: &'a Application, role: &str) -> Two<'a> {
    let mut ann = sign_up(app, ANN).await;
    let mut bo = sign_up(app, BO).await;
    let id = ann.organize("Bakers").await;
    let code = code_in(&ann.invite(id, role).await);
    bo.join(&code).await.assert_redirect_to(page_of(id));
    Two {
        ann,
        bo,
        ann_id: id_of(ANN.email).await,
        bo_id: id_of(BO.email).await,
        id,
    }
}

async fn block(person: Uuid) {
    let now = laravel::now().timestamp();
    db::table("bans")
        .insert(values! { id: uuid7(), person_id: person, reason: "Why", banned_by: uuid7(), banned_at: now })
        .await
        .unwrap();
}

// Making one, and its name.

#[laravel::test(app = create)]
async fn an_organization_has_an_owner_and_a_name(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    for (typed, says) in [
        ("", "Please write a name"),
        (" \u{200b}\n", "Please write a name"),
        (&"å".repeat(201), "too long"),
    ] {
        ann.post("/account/organizations", &[("name", typed)])
            .await
            .assert_redirect_to("/account/organizations/new");
        assert_says(&ann.get("/account/organizations/new").await, says);
    }
    assert_eq!(count("accounts").await, 1);

    let id = ann.organize("  The \u{202e}<b>Bakers</b>\n").await;
    assert_eq!(role_of(id_of(ANN.email).await, id).await.as_deref(), Some("owner"));
    let page = ann.get(&page_of(id)).await;
    assert_says(&page, "Your organization is ready");
    assert_says(&page, "The &lt;b&gt;Bakers&lt;");
    assert_never_says(&page, "<b>Bakers");
    assert_says(&ann.get("/account").await, &page_of(id));

    let path = format!("{}/name", page_of(id));
    ann.post(&path, &[("name", "Smiths")])
        .await
        .assert_redirect_to(page_of(id));
    ann.post(&path, &[("name", " Smiths ")]).await;
    ann.post(&path, &[("name", "")]).await;
    let name: Option<String> = db::table("accounts").filter(col("id").eq(id)).value("name").await?;
    assert_eq!(name.as_deref(), Some("Smiths"));
    assert_eq!(
        (
            logged("organization_created").await,
            logged("organization_renamed").await
        ),
        (1, 1)
    );
    // Her own account has her name still.
    assert_says(&ann.get("/account/details").await, "name=\"name\" value=\"Ann\"");
    Ok(())
}

#[laravel::test(app = create)]
async fn ten_organizations_and_invitations_a_day_together(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("One").await;
    for _ in 0..4 {
        ann.organize("Another").await;
        // One that isn't made doesn't count.
        ann.post("/account/organizations", &[("name", "")]).await;
        ann.invite(id, "nobody").await;
    }
    for _ in 0..5 {
        ann.invite(id, "member").await.assert_ok();
    }
    ann.invite(id, "member").await.assert_status(429);
    ann.post("/account/organizations", &[("name", "x")])
        .await
        .assert_status(429);
    assert_eq!((count("accounts").await, count("invitations").await), (6, 5));
    // For each person.
    let mut bo = sign_up(&app, BO).await;
    bo.organize("Bo's").await;
}

// Somebody else's.

/// Every address of an organization, straight from the router, so a new one can't be forgotten.
fn addresses(app: &Application, id: Uuid, person: Uuid) -> Vec<String> {
    let mut all: Vec<_> = app
        .routes()
        .iter()
        .map(|route| format!("/{}", route.uri.trim_matches('/')))
        .filter(|uri| uri.starts_with("/account/organizations/{id}"))
        .map(|uri| {
            uri.replace("{id}", &id.to_string())
                .replace("{person}", &person.to_string())
        })
        .collect();
    all.dedup();
    assert!(all.len() > 12, "{all:?}");
    all
}

const EVERY_FIELD: [(&str, &str); 6] = [
    ("name", "Mallory"),
    ("role", "owner"),
    ("on", "true"),
    ("agrees", "true"),
    ("text", "x"),
    ("x", "y"),
];

/// Someone who changes an ID in an address gets nowhere, and doesn't learn whether there's such an organization.
#[laravel::test(app = create)]
async fn an_organization_of_others_is_like_one_that_does_not_exist(app: Application) {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    team.ann.reserve_for(team.id, "bakery").await;
    let code = code_in(&team.ann.invite(team.id, "owner").await);
    let mut cy = sign_up(&app, CY).await;
    let invitation: Uuid = db::table("invitations")
        .filter(col("used_at").is_null())
        .value("id")
        .await
        .unwrap()
        .unwrap();
    let own: Uuid = db::table("memberships")
        .filter(col("person_id").eq(team.ann_id) & col("account_id").ne(team.id))
        .value("account_id")
        .await
        .unwrap()
        .unwrap();
    let before = everything().await;
    let mut answers = BTreeMap::new();
    for (which, organization) in [("theirs", team.id), ("none", uuid7()), ("personal", own)] {
        for path in addresses(&app, organization, team.bo_id) {
            let path = path.replace("{invitation}", &invitation.to_string());
            let mut get = cy.get(&path).await;
            if get.status() == 303 {
                get = cy.follow(&get).await;
            }
            let mut post = cy.post(&path, &EVERY_FIELD).await;
            if post.status() == 303 {
                post = cy.follow(&post).await;
            }
            let end = path.replace(&organization.to_string(), "");
            for answer in [&get, &post] {
                assert_never_says(answer, "Bakers");
                assert!(
                    [404, 405].contains(&answer.status().as_u16()),
                    "{path}: {}",
                    answer.status()
                );
            }
            answers
                .entry(end)
                .or_insert_with(Vec::new)
                .push((which, get.text(), post.text()));
        }
    }
    for (path, all) in answers {
        let first = (&all[0].1, &all[0].2);
        assert!(all.iter().all(|one| (&one.1, &one.2) == first), "{path}");
    }
    // A personal account isn't an organization to its owner either.
    for path in addresses(&app, own, team.ann_id) {
        team.ann
            .post(&path.replace("{invitation}", &invitation.to_string()), &EVERY_FIELD)
            .await;
    }
    assert_eq!(everything().await, before);
    for path in ["/account", "/account/organizations"] {
        assert_never_says(&cy.get(path).await, "Bakers");
    }

    // Her names aren't there for him either.
    cy.reserve_for(team.id, "mallory")
        .await
        .assert_redirect_to("/account/names/new");
    cy.reserve_for(own, "mallory")
        .await
        .assert_redirect_to("/account/names/new");
    assert_eq!(count("site_names").await, 1);
    // The link still works for whoever has it.
    cy.join(&code).await.assert_redirect_to(page_of(team.id));
}

/// An invitation of one organization isn't cancelled through another, and nor is a member removed.
#[laravel::test(app = create)]
async fn an_owner_of_one_organization_has_no_power_in_another(app: Application) {
    let _http = honest();
    let mut team = two(&app, "member").await;
    team.ann.invite(team.id, "member").await;
    let mut cy = sign_up(&app, CY).await;
    let other = cy.organize("Smiths").await;
    let invitation: Uuid = db::table("invitations")
        .filter(col("used_at").is_null())
        .value("id")
        .await
        .unwrap()
        .unwrap();
    let before = everything().await;
    cy.post(&format!("{}/invitations/{invitation}/cancel", page_of(other)), &[])
        .await
        .assert_redirect_to(page_of(other));
    cy.take_out(other, team.bo_id).await;
    cy.give_role(other, team.bo_id, "owner").await;
    assert_eq!(everything().await, before);
}

// Roles.

/// The table in Decision 13, by what really happens.
#[laravel::test(app = create)]
async fn each_role_does_what_the_record_says(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "member").await;
    let id = team.id;
    team.ann.reserve_for(id, "bakery").await;
    let name: Uuid = db::table("site_names").value("id").await?.unwrap();
    // Someone of each role whom Bo tries to remove.
    let of_role = async |role: &str| {
        let person = uuid7();
        let now = laravel::now().timestamp();
        db::table("people")
            .insert(values! {
                id: person, name: "Someone", email: format!("{person}@example.com"), created_at: now,
                last_signed_in_at: now,
            })
            .await
            .unwrap();
        db::table("memberships")
            .insert(values! { account_id: id, person_id: person, role: role, created_at: now })
            .await
            .unwrap();
        person
    };
    for (role, names, people, runs_it) in [
        ("owner", true, true, true),
        ("admin", true, true, false),
        ("member", false, false, false),
        ("billing", false, false, false),
        // One that this version doesn't know.
        ("someone", false, false, false),
    ] {
        db::table("memberships")
            .filter(col("person_id").eq(team.bo_id) & col("account_id").eq(id))
            .update(values! { role: role })
            .await?;
        db::table("rate_limits").delete().await?;
        // Everyone sees the names and the members.
        let page = team.bo.get(&page_of(id)).await;
        assert_says(&page, "bakery");
        assert_says(&page, "Ann");
        assert_eq!(page.text().contains(ANN.email), people, "{role} sees addresses");
        team.bo.get(&format!("/account/names/{name}")).await.assert_ok();

        // Site names.
        team.bo.reserve_for(id, &format!("cake-{role}")).await;
        let reserved = db::table("site_names").filter(col("name").eq(format!("cake-{role}")));
        assert_eq!(reserved.exists().await?, names, "{role} reserves");
        team.bo.post(&format!("/account/names/{name}/release"), &[]).await;
        let released = db::table("site_names").filter(col("released_at").is_not_null());
        assert_eq!(released.exists().await?, names, "{role} releases");
        team.bo.post(&format!("/account/names/{name}/take-back"), &[]).await;

        // People.
        for theirs in ["owner", "admin", "member", "billing", "someone"] {
            let is_above = ["owner", "someone"].contains(&theirs);
            let may = people && (runs_it || !is_above);
            if theirs != "someone" {
                let answer = team.bo.invite(id, theirs).await;
                assert_eq!(answer.status() == 200, may, "{role} invites {theirs}");
            }
            let person = of_role(theirs).await;
            team.bo.take_out(id, person).await;
            assert_eq!(role_of(person, id).await.is_none(), may, "{role} removes {theirs}");
            let person = of_role(theirs).await;
            let to = if theirs == "billing" { "member" } else { "billing" };
            team.bo.give_role(id, person, to).await;
            assert_eq!(
                role_of(person, id).await.as_deref() == Some(to),
                runs_it,
                "{role} changes {theirs}"
            );
        }

        // The organization itself.
        let title = format!("Of {role}");
        team.bo
            .post(&format!("{}/name", page_of(id)), &[("name", &title)])
            .await;
        let named = db::table("accounts").filter(col("name").eq(&title)).exists().await?;
        assert_eq!(named, runs_it, "{role} renames");
        team.bo.demand_two_factor(id, true).await;
        if !runs_it {
            team.bo.post(&format!("{}/delete", page_of(id)), &[]).await;
        }
        let demands = db::table("accounts").filter(col("two_factor_since").is_not_null());
        assert_eq!((demands.exists().await?, count("accounts").await), (false, 3), "{role}");
    }
    Ok(())
}

/// The roles in the code are the ones in the table, whatever a page shows.
#[test]
fn only_an_owner_is_above_an_admin() {
    for role in Role::ALL {
        assert!(Role::Owner.may_invite_and_remove(role));
        assert_eq!(Role::Admin.may_invite_and_remove(role), role != Role::Owner);
        assert!(!Role::Member.may_invite_and_remove(role) && !Role::Billing.may_invite_and_remove(role));
        assert_eq!(role.may_run_it(), role == Role::Owner);
    }
}

#[laravel::test(app = create)]
async fn nobody_raises_their_own_role(app: Application) {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let (id, ann, bo) = (team.id, team.ann_id, team.bo_id);
    for role in ["owner", "admin", "member"] {
        team.bo.give_role(id, bo, role).await;
        team.bo.give_role(id, ann, role).await;
    }
    team.bo.take_out(id, ann).await;
    team.bo.invite(id, "owner").await.assert_redirect_to(page_of(id));
    // An owner's invitation isn't his to cancel. Its code would be, and nobody shows it to him.
    let made = team.ann.invite(id, "owner").await;
    let page = team.bo.get(&page_of(id)).await;
    assert_never_says(&page, &code_in(&made));
    let owners: Uuid = db::table("invitations")
        .filter(col("role").eq("owner"))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    let cancel = format!("{}/invitations/{owners}/cancel", page_of(id));
    assert_never_says(&page, &cancel);
    team.bo.post(&cancel, &[]).await;
    assert_eq!(
        db::table("invitations")
            .filter(col("id").eq(owners))
            .count()
            .await
            .unwrap(),
        1
    );
    // His own link gives him nothing either.
    let mine = code_in(&team.bo.invite(id, "admin").await);
    team.bo.post("/invitation", &[("code", &mine)]).await;
    assert_never_says(&team.bo.get("/invitation/opened").await, "/invitation/accept");
    assert_eq!(role_of(bo, id).await.as_deref(), Some("admin"));
    assert_eq!(role_of(ann, id).await.as_deref(), Some("owner"));
    // Nor does a made-up role.
    team.ann.give_role(id, bo, "god").await;
    assert_eq!(logged("role_changed").await, 0);
}

#[laravel::test(app = create)]
async fn there_is_always_an_owner_who_can_act(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let (id, ann, bo) = (team.id, team.ann_id, team.bo_id);
    let still = async || role_of(ann, id).await;
    // Alone.
    team.ann
        .leave_it(id)
        .await
        .assert_redirect_to(format!("{}/leave", page_of(id)));
    assert_says(
        &team.ann.get(&format!("{}/leave", page_of(id))).await,
        "You can’t leave Bakers yet",
    );
    team.ann.give_role(id, ann, "admin").await;
    assert_says(&team.ann.get(&page_of(id)).await, "always has an owner");
    assert_eq!(still().await.as_deref(), Some("owner"));

    // Another owner who is blocked can't act.
    team.ann.give_role(id, bo, "owner").await;
    block(bo).await;
    team.ann.give_role(id, ann, "admin").await;
    team.ann.leave_it(id).await;
    team.ann
        .post("/account/delete", &[])
        .await
        .assert_redirect_to("/account/delete");
    assert_eq!(still().await.as_deref(), Some("owner"));

    // But one who can is enough.
    db::table("bans").delete().await?;
    team.ann
        .give_role(id, ann, "member")
        .await
        .assert_redirect_to(page_of(id));
    assert_eq!(still().await.as_deref(), Some("member"));
    // And now Bo is the only one.
    team.bo.leave_it(id).await;
    assert_eq!(role_of(bo, id).await.as_deref(), Some("owner"));
    team.ann.leave_it(id).await.assert_redirect_to("/account/organizations");
    team.ann.get(&page_of(id)).await.assert_status(404);
    assert_eq!((still().await, logged("organization_left").await), (None, 1));
    Ok(())
}

/// Decision 44: whoever has only a stolen session can't change who owns an organization, nor delete it.
#[laravel::test(app = create)]
async fn a_change_of_owners_needs_a_fresh_check(app: Application) {
    let _http = honest();
    let team = two(&app, "admin").await;
    let id = team.id;
    app.travel(11.minutes());
    let before = everything().await;
    let mut ann = team.ann.clone();
    for answer in [
        ann.give_role(id, team.bo_id, "owner").await,
        ann.give_role(id, team.ann_id, "admin").await,
        ann.invite(id, "owner").await,
        ann.demand_two_factor(id, true).await,
        ann.get(&format!("{}/delete", page_of(id))).await,
        ann.post(&format!("{}/delete", page_of(id)), &[]).await,
        ann.leave_it(id).await,
    ] {
        let to = answer.header("location").unwrap_or_default();
        assert!(to.starts_with("/account/confirm?next=/account/organizations/"), "{to}");
    }
    assert_eq!(everything().await, before);

    // The rest doesn't, as Decision 44 has it.
    ann.give_role(id, team.bo_id, "member").await;
    ann.invite(id, "admin").await.assert_ok();
    assert_eq!(role_of(team.bo_id, id).await.as_deref(), Some("member"));

    // An owner who is removed is a change of owners too.
    ann.go("google", "confirm", ANN).await;
    ann.give_role(id, team.bo_id, "owner").await;
    app.travel(11.minutes());
    let to = ann.take_out(id, team.bo_id).await;
    assert!(to.header("location").unwrap().starts_with("/account/confirm"));
    assert_eq!(role_of(team.bo_id, id).await.as_deref(), Some("owner"));
}

/// The browser may have left the page before the answer arrives, or have asked for two pages at once.
#[laravel::test(app = create)]
async fn an_answer_that_never_arrives_after_a_change_elsewhere_signs_nobody_out(app: Application) {
    let _http = honest();
    let mut team = two(&app, "member").await;
    let id = team.id;
    let mut elsewhere = Browser::new(&app);
    elsewhere.sign_in("google", BO).await;
    for change in ["admin", "member", "out", "login"] {
        match change {
            "out" => drop(team.ann.take_out(id, team.bo_id).await),
            "login" => drop(elsewhere.connect("github", BO).await),
            role => drop(team.ann.give_role(id, team.bo_id, role).await),
        }
        // The same browser, and what it was told is lost.
        team.bo.clone().get("/account").await.assert_ok();
        assert_eq!(team.bo.who().await.as_deref(), Some(BO.email), "{change}");
    }
    // Each new role is written down twice: for the organization and for the person.
    assert_eq!((logged("role_changed").await, logged("login_connected").await), (4, 1));
}

#[laravel::test(app = create)]
async fn whoever_is_removed_is_out_at_once_and_the_names_stay(app: Application) {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.bo.reserve_for(id, "bakery").await;
    let link = code_in(&team.bo.invite(id, "member").await);
    let name: Uuid = db::table("site_names").value("id").await.unwrap().unwrap();
    team.ann.take_out(id, team.bo_id).await.assert_redirect_to(page_of(id));
    for path in [page_of(id), format!("/account/names/{name}")] {
        team.bo.get(&path).await.assert_status(404);
    }
    team.bo
        .post(&format!("/account/names/{name}/release"), &[])
        .await
        .assert_status(404);
    team.bo.reserve_for(id, "cakes").await;
    for path in ["/account", "/account/names"] {
        assert_never_says(&team.bo.get(path).await, "bakery");
    }
    assert_says(&team.ann.get(&page_of(id)).await, "bakery");
    assert_eq!((count("site_names").await, count("invitations").await), (1, 1));
    // The way back that he left behind is gone.
    team.bo
        .post("/invitation", &[("code", &link)])
        .await
        .assert_redirect_to("/invitation?say=over");
    // The log says who did what to whom, and where.
    let mut targets: Vec<Option<Uuid>> = db::table("audit_log")
        .filter(col("action").eq("user_removed") & col("person_id").eq(team.ann_id))
        .pluck("target_id")
        .await
        .unwrap();
    // IDs from the same millisecond have no order.
    targets.sort_by_key(|target| *target != Some(id));
    assert_eq!(targets, [Some(id), Some(team.bo_id)]);
}

// Two-factor sign-in.

#[laravel::test(app = create)]
async fn a_member_without_two_factor_cannot_open_an_organization_that_needs_it(
    app: Application,
) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.bo.reserve_for(id, "bakery").await;
    let name: Uuid = db::table("site_names").value("id").await?.unwrap();
    let link = code_in(&team.bo.invite(id, "member").await);

    // Whoever asks for it must have it.
    team.ann.demand_two_factor(id, true).await;
    let page = team.ann.get(&format!("{}/two-factor", page_of(id))).await;
    assert_says(&page, "Turn it on for your own account first");
    assert_eq!(logged("two_factor_required").await, 0);
    let (secret, _) = team.ann.turn_on().await;
    let page = team.ann.get(&format!("{}/two-factor", page_of(id))).await;
    assert_says(&page, "1 member doesn’t");
    team.ann
        .demand_two_factor(id, true)
        .await
        .assert_redirect_to(page_of(id));
    team.ann.demand_two_factor(id, true).await;
    assert_eq!(logged("two_factor_required").await, 1);
    assert_says(&team.ann.get(&page_of(id)).await, "Can’t open the organization yet");

    // Bo is a member still, and has nothing of it.
    let page = team.bo.get(&page_of(id)).await;
    assert_says(&page, "This organization needs two-factor sign-in");
    for hidden in ["bakery", ANN.email, "Make a link"] {
        assert_never_says(&page, hidden);
    }
    assert_says(&team.bo.get("/account").await, "Bakers needs two-factor sign-in.");
    assert_says(&team.bo.get("/account/organizations").await, "Needs two-factor sign-in");
    for path in ["/account", "/account/names"] {
        assert_never_says(&team.bo.get(path).await, "bakery");
    }
    assert_never_says(&team.bo.get("/account/names/new").await, "Bakers");
    let before = everything().await;
    team.bo.get(&format!("/account/names/{name}")).await.assert_status(404);
    team.bo
        .post(&format!("/account/names/{name}/release"), &[])
        .await
        .assert_status(404);
    team.bo.reserve_for(id, "cakes").await;
    team.bo.invite(id, "member").await;
    team.bo.take_out(id, team.ann_id).await;
    team.bo.post("/invitation", &[("code", &link)]).await;
    team.bo.get("/invitation/opened").await;
    for path in addresses(&app, id, team.ann_id) {
        if !path.ends_with("/leave") {
            team.bo
                .post(&path.replace("{invitation}", &uuid7().to_string()), &EVERY_FIELD)
                .await;
        }
    }
    assert_eq!(everything().await, before);
    // It's somebody else's name to him now, and the page doesn't say whose.
    let mut check = team.bo.clone();
    let answer = check.post("/account/names/check", &[("name", "bakery")]).await;
    assert_says(&answer, "bakery is taken");
    let file: Value = serde_json::from_str(&team.bo.post("/account/data", &[]).await.text())?;
    assert_eq!(file["accounts"].as_array().unwrap().len(), 2);
    assert_eq!(file["site_names"].as_array().unwrap().len(), 0);

    // With it on, all is as before.
    team.bo.turn_on().await;
    assert_says(&team.bo.get(&page_of(id)).await, "bakery");
    // And off again.
    team.bo.post("/account/two-factor/off", &[]).await;
    assert_says(&team.bo.get("/account").await, "You can’t open it until");
    assert_says(&team.bo.get(&page_of(id)).await, "needs two-factor sign-in");
    // He may always leave.
    team.bo.get(&format!("{}/leave", page_of(id))).await.assert_ok();
    team.bo.leave_it(id).await.assert_redirect_to("/account/organizations");

    // An owner without it is shut out too. So nobody ends the rule with only a login.
    app.travel(1.minutes());
    team.ann.post("/account/confirm", &[("code", &code(&secret, 0))]).await;
    team.ann.post("/account/two-factor/off", &[]).await;
    team.ann.demand_two_factor(id, false).await;
    assert_eq!(logged("two_factor_not_required").await, 0);
    team.ann.turn_on().await;
    team.ann.demand_two_factor(id, false).await;
    assert_eq!(logged("two_factor_not_required").await, 1);
    Ok(())
}

// Site names.

#[laravel::test(app = create)]
async fn a_name_is_for_the_account_that_was_chosen(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    // Without an organization there's no question.
    let mut cy = sign_up(&app, CY).await;
    assert_never_says(&cy.get("/account/names/new").await, "Who is it for?");

    let page = team.bo.get(&format!("/account/names/new?account={id}")).await;
    assert_says(&page, "Who is it for?");
    assert_says(&page, &format!("value=\"{id}\" required checked"));
    let page = team.bo.get("/account/names/new").await;
    assert_never_says(&page, &format!("value=\"{id}\" required checked"));

    team.bo.reserve_for(id, "bakery").await;
    team.bo.post("/account/names", &[("name", "my-own")]).await;
    let of = async |name: &str| -> Uuid {
        let row = db::table("site_names").filter(col("name").eq(name));
        row.value("account_id").await.unwrap().unwrap()
    };
    assert_eq!(of("bakery").await, id);
    assert_ne!(of("my-own").await, id);
    // Everyone in it sees it, with whose it is. His own is only his.
    for (path, whose) in [
        ("/account", "<small>Bakers</small>"),
        ("/account/names", "<span>Bakers</span>"),
    ] {
        let page = team.ann.get(path).await;
        assert_says(&page, "bakery");
        assert_says(&page, whose);
        assert_never_says(&page, "my-own");
    }
    // An idea is for the same account, before and after a try.
    let account = id.to_string();
    for path in ["/account/names/check", "/account/names"] {
        let page = cy.post(path, &[("name", "bakery")]).await;
        assert_never_says(&page, &account);
        let page = team.bo.post(path, &[("name", "x"), ("account", &account)]).await;
        assert_says(&page, &account);
    }
    // To Ann it's her organization's, whatever account she chose.
    let page = team.ann.post("/account/names", &[("name", "bakery")]).await;
    assert_says(&page, "You have bakery already");
    Ok(())
}

// Deleting.

/// Every table that names an account. A new one must have a row here, and be in `organizations::remove`.
#[laravel::test(app = create)]
async fn nothing_of_a_deleted_organization_stays(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    let other = team.bo.organize("Smiths").await;
    let now = laravel::now().timestamp();
    for (number, account) in [id, other].into_iter().enumerate() {
        let person = uuid7();
        db::table("site_names")
            .insert(values! { id: uuid7(), name: format!("bakery-{number}"), account_id: account, reserved_at: now })
            .await?;
        db::table("invitations")
            .insert(values! {
                id: uuid7(), account_id: account, role: "admin", code_hash: uuid7().to_string(), invited_by: person,
                created_at: now, expires_at: now,
            })
            .await?;
        // Of the version before this one.
        db::table("ownership_offers")
            .insert(values! {
                account_id: account, person_id: person, offered_by: person, offered_at: now, expires_at: now,
            })
            .await?;
        db::table("owner_searches")
            .insert(values! {
                account_id: account, asked_by: person, asked_at: now, asks_admins: true, until: now,
            })
            .await?;
        db::table("owner_refusals")
            .insert(values! { account_id: account, person_id: person })
            .await?;
        db::table("reserving_stops")
            .insert(values! { id: uuid7(), account_id: account, reason: "x", stopped_by: person, stopped_at: now })
            .await?;
        db::table("hosted_sites")
            .insert(values! {
                id: uuid7(), site_name_id: uuid7(), name: "x", account_id: account, made_by: person, title: "X",
                language: "en", wish: "runs", round: 1, state_round: 0, made_at: now, changed_at: now,
            })
            .await?;
        db::table("name_reviews")
            .insert(values! { id: uuid7(), account_id: account, listed_at: now })
            .await?;
        db::table("name_cases")
            .insert(values! { id: uuid7(), account_id: account, reason: "x", warned_by: person, warned_at: now })
            .await?;
        db::table("name_complaints")
            .insert(values! {
                id: uuid7(), name: "x", account_id: account, complained_by: "x", complaint: "x", added_by: person,
                added_at: now,
            })
            .await?;
    }
    let schema = componentor_migrations::testing::schema(&db::default_connection()?).await;
    let theirs: Vec<_> = schema
        .iter()
        .filter(|(_, columns)| columns.join("").contains("\"account_id\""))
        .map(|(table, _)| table.as_str())
        .collect();
    let of = async |table: &str, account: Uuid| {
        let rows = db::table(table).filter(col("account_id").eq(account)).count();
        rows.await.unwrap()
    };
    let mut before = Vec::new();
    for table in &theirs {
        assert!(of(table, id).await > 0, "the test puts nothing in {table}");
        before.push(of(table, other).await);
    }
    let page = team.ann.get(&format!("{}/delete", page_of(id))).await;
    assert_says(&page, "1 site name is released");
    assert_says(&page, "1 other member loses access");
    team.ann
        .post(&format!("{}/delete", page_of(id)), &[])
        .await
        .assert_redirect_to("/account/organizations");
    for (table, before) in theirs.iter().zip(before) {
        assert_eq!((of(table, id).await, of(table, other).await), (0, before), "{table}");
    }
    // Hers, Bo's and Bo's other organization.
    assert_eq!((count("accounts").await, count("people").await), (3, 2));
    team.bo.get(&page_of(id)).await.assert_status(404);
    // The names are free after 7 days, and not a moment before.
    team.bo.reserve_for(other, "bakery-0").await;
    assert_eq!(count("site_names").await, 2);
    app.travel(7.days());
    let mut bo = sign_up(&app, DI).await;
    bo.post("/account/names", &[("name", "bakery-0")]).await;
    assert_eq!(logged("site_name_reserved").await, 1);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_account_goes_only_when_no_organization_needs_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    let alone = team.ann.organize("Only me").await;
    let page = team.ann.get("/account/delete").await;
    assert_says(&page, "You can’t delete your account yet");
    assert_says(&page, &page_of(id));
    assert_says(&page, &page_of(alone));
    assert_never_says(&page, "Delete my account");
    team.ann
        .post("/account/delete", &[])
        .await
        .assert_redirect_to("/account/delete");

    // Handed over and deleted, so nothing is in the way.
    team.ann.give_role(id, team.bo_id, "owner").await;
    team.ann.post(&format!("{}/delete", page_of(alone)), &[]).await;
    let page = team.ann.get("/account/delete").await;
    assert_says(&page, "you leave every organization");
    team.ann
        .post("/account/delete", &[])
        .await
        .assert_redirect_to("/account");
    app.travel(7.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (1, 2));
    assert_eq!(role_of(team.bo_id, id).await.as_deref(), Some("owner"));
    Ok(())
}

/// Someone who is blocked can't hand anything over. What only they have goes with them, so they can always leave it.
/// What others need stays until staff have found another owner.
#[laravel::test(app = create)]
async fn a_blocked_owner_can_delete_the_account_unless_others_need_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "member").await;
    let id = team.id;
    let alone = team.ann.organize("Only me").await;
    team.ann.reserve_for(alone, "mine").await;
    let mut cy = staff(&app, CY).await;
    cy.block(team.ann_id).await;
    let mut ann = team.ann.clone();
    ann.cookie = None;
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/account/blocked");
    let page = ann.get("/account/blocked").await;
    assert_says(&page, "You can’t open them while you’re blocked");
    assert_says(&page, "no other owner who can act");
    let page = ann.get("/account/delete").await;
    assert_says(&page, "you can’t hand them over yourself");
    assert_never_says(&page, "Only me");
    ann.post("/account/delete", &[])
        .await
        .assert_redirect_to("/account/delete");

    // The others carry on, and she has lost it.
    assert_says(&team.bo.get(&page_of(id)).await, "Your role: <b>Member</b>");
    ann.get(&page_of(id)).await.assert_redirect_to("/account/blocked");
    let file: Value = serde_json::from_str(&ann.post("/account/data", &[]).await.text())?;
    assert_eq!(file["site_names"].as_array().unwrap().len(), 0);

    // Nobody else is left in it.
    team.bo.leave_it(id).await;
    let page = ann.get("/account/delete").await;
    assert_says(&page, "the organization Only me, because nobody else belongs to it");
    ann.post("/account/delete", &[]).await.assert_redirect_to("/account");
    app.travel(7.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (2, 2));
    // The log says what became of it (Decision 15).
    let gone = db::table("audit_log").filter(col("action").eq("organization_deleted") & col("target_id").eq(alone));
    let by: Option<Uuid> = gone.value("person_id").await?;
    assert_eq!(by, Some(team.ann_id));
    let released = db::table("site_names").filter(col("account_id").is_null() & col("released_at").is_not_null());
    assert_eq!(released.count().await?, 1);
    Ok(())
}

// Warnings.

/// A warning about one of its names, as staff write it.
async fn warn(account: Uuid, name: &str) -> Uuid {
    let (case, now) = (uuid7(), laravel::now().timestamp());
    let id: Uuid = db::table("site_names")
        .filter(col("name").eq(name))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    db::table("name_cases")
        .insert(values! { id: case, account_id: account, reason: "Too many", warned_by: uuid7(), warned_at: now })
        .await
        .unwrap();
    db::table("name_case_names")
        .insert(values! { case_id: case, site_name_id: id, name: name })
        .await
        .unwrap();
    case
}

/// There's one answer for the whole organization. Someone who was blocked can't spoil it for the others.
#[laravel::test(app = create)]
async fn a_blocked_member_answers_no_warning_that_another_can(app: Application) {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.ann.reserve_for(id, "bakery").await;
    let case = warn(id, "bakery").await;
    let page = team.bo.get("/account").await;
    assert_says(&page, "We may have to release a site name");
    assert_says(&page, "It belongs to <b>Bakers</b>");
    let mut cy = staff(&app, CY).await;
    cy.block(team.ann_id).await;
    team.ann.cookie = None;
    team.ann.go("google", "sign-in", ANN).await;
    let answer = format!("/account/cases/{case}/answer");
    assert_never_says(&team.ann.get("/account/blocked").await, "bakery");
    team.ann.post(&answer, &[("text", "Spoiled")]).await.assert_status(404);
    team.bo.post(&answer, &[("text", "We bake")]).await;
    let said = db::table("name_cases").value("answer").await.unwrap();
    assert_eq!(said, Some(Some("We bake".to_owned())));

    // With nobody else who could, it's as with an account of her own.
    db::table("name_cases")
        .update(values! { answer: None::<String>, answered_at: None::<laravel::time::Timestamp> })
        .await
        .unwrap();
    db::table("memberships")
        .filter(col("person_id").eq(team.bo_id) & col("account_id").eq(id))
        .update(values! { role: "member" })
        .await
        .unwrap();
    assert_never_says(&team.bo.get("/account").await, "We may have to release");
    assert_says(&team.ann.get("/account/blocked").await, "bakery");
    team.ann.post(&answer, &[("text", "I bake")]).await;
    assert_eq!(logged("warning_answered").await, 2);
}

#[laravel::test(app = create)]
async fn no_script_runs_on_the_pages_of_an_organization(app: Application) {
    let _http = honest();
    const SCRIPT: &str = "<script>alert(1)</script><img src=x onerror=alert(1)>\"'>";
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.bo.post("/account/details/name", &[("name", SCRIPT)]).await;
    team.ann
        .post(&format!("{}/name", page_of(id)), &[("name", SCRIPT)])
        .await;
    let link = team.ann.invite(id, "member").await;
    let mut cy = sign_up(&app, CY).await;
    cy.post("/invitation", &[("code", &code_in(&link))]).await;
    let mut pages = vec![link, cy.get("/invitation/opened").await];
    for path in [
        "/account",
        "/account/organizations",
        "/account/names",
        "/account/names/new",
        "/account/delete",
    ] {
        pages.push(team.ann.get(path).await);
    }
    let member = format!("/members/{}", team.bo_id);
    for end in ["", "/two-factor", "/delete", "/leave", &member] {
        pages.push(team.ann.get(&format!("{}{end}", page_of(id))).await);
    }
    for page in pages {
        page.assert_ok();
        assert_never_says(&page, "<script>alert");
        assert_never_says(&page, "<img");
    }
}

/// A review that led to the block of an owner is about that person. Only those who are blocked read it.
#[laravel::test(app = create)]
async fn the_file_of_a_member_never_says_that_another_was_blocked(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    team.ann.reserve_for(team.id, "bakery").await;
    let personal: Uuid = app::people::personal_account_id(team.ann_id).await?.unwrap();
    let now = laravel::now().timestamp();
    for account in [team.id, personal] {
        let review = uuid7();
        db::table("name_reviews")
            .insert(values! { id: review, account_id: account, listed_at: now })
            .await?;
        db::table("name_review_signs")
            .insert(values! { review_id: review, sign: "fast", names: 12, seen_at: now })
            .await?;
    }
    let mut cy = staff(&app, CY).await;
    cy.block(team.ann_id).await;
    let block: Uuid = db::table("bans").value("id").await?.unwrap();

    let theirs = team.bo.post("/account/data", &[]).await.text();
    let file: Value = serde_json::from_str(&theirs)?;
    assert_eq!(file["site_name_reviews"], serde_json::json!([]));
    assert!(!theirs.contains(&block.to_string()), "{theirs}");

    // One that led to a warning too is for whoever can answer that, but it doesn't mention the block.
    let case = warn(team.id, "bakery").await;
    let review: Uuid = db::table("name_reviews")
        .filter(col("account_id").eq(team.id))
        .value("id")
        .await?
        .unwrap();
    db::table("name_cases")
        .filter(col("id").eq(case))
        .update(values! { review_id: review })
        .await?;
    let theirs = team.bo.post("/account/data", &[]).await.text();
    let file: Value = serde_json::from_str(&theirs)?;
    assert_eq!(file["site_name_reviews"][0]["id"], review.to_string());
    assert_eq!(file["site_name_reviews"][0]["block_id"], Value::Null);
    assert!(!theirs.contains(&block.to_string()), "{theirs}");

    // Ann reads why she was blocked, as far as it's about an account that is still hers to answer for.
    team.ann.cookie = None;
    team.ann.go("google", "sign-in", ANN).await;
    let hers: Value = serde_json::from_str(&team.ann.post("/account/data", &[]).await.text())?;
    assert_eq!(hers["site_name_reviews"].as_array().unwrap().len(), 1);
    assert_eq!(hers["site_name_reviews"][0]["block_id"], block.to_string());
    Ok(())
}

/// Decision 52: the right to delete the account stays during a block. While another owner stays behind, even a
/// blocked one, nothing is lost. The last one takes the organization along.
#[laravel::test(app = create)]
async fn two_blocked_owners_can_both_delete_their_accounts(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "owner").await;
    block(team.ann_id).await;
    block(team.bo_id).await;
    let page = team.ann.get("/account/delete").await;
    assert_never_says(&page, "You can’t delete your account yet");
    // Bo is still there, so it stays for now.
    assert_never_says(&page, "the organization Bakers");
    team.ann
        .post("/account/delete", &[])
        .await
        .assert_redirect_to("/account");
    app.travel(1.days());
    team.bo.cookie = None;
    team.bo.go("google", "sign-in", BO).await;
    team.bo
        .post("/account/delete", &[])
        .await
        .assert_redirect_to("/account");
    app.travel(6.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (1, 2));
    team.bo.cookie = None;
    team.bo.go("google", "sign-in", BO).await;
    let page = team.bo.get("/account/delete").await;
    assert_says(&page, "the organization Bakers, because nobody else belongs to it");
    app.travel(1.days());
    app::leaving::delete_due().await?;
    assert_eq!((count("people").await, count("accounts").await), (0, 0));
    assert_eq!(
        (logged("deletion_dropped").await, logged("organization_deleted").await),
        (0, 1)
    );
    Ok(())
}

/// Someone who isn't blocked can still hand it over, so another owner who is blocked isn't enough.
#[laravel::test(app = create)]
async fn a_blocked_owner_does_not_free_the_one_who_can_act(app: Application) {
    let _http = honest();
    let mut team = two(&app, "owner").await;
    block(team.bo_id).await;
    assert_says(
        &team.ann.get("/account/delete").await,
        "You can’t delete your account yet",
    );
    assert_never_says(
        &team.bo.get("/account/delete").await,
        "You can’t delete your account yet",
    );
}

/// Someone who is blocked can't turn on two-factor sign-in, so an organization that asks for it can't ask them.
#[laravel::test(app = create)]
async fn a_blocked_owner_without_two_factor_can_answer_if_nobody_else_can(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.ann.reserve_for(id, "bakery").await;
    let case = warn(id, "bakery").await;
    let answer = format!("/account/cases/{case}/answer");
    db::table("accounts")
        .filter(col("id").eq(id))
        .update(values! { two_factor_since: laravel::now().timestamp() })
        .await?;
    block(team.ann_id).await;
    // Bo can't open it either, so he isn't somebody else who can.
    assert_never_says(&team.bo.get("/account").await, "bakery");
    assert_says(&team.ann.get("/account/blocked").await, "bakery");
    // With two-factor sign-in, he is.
    team.bo.turn_on().await;
    assert_says(&team.bo.get("/account").await, "bakery");
    assert_never_says(&team.ann.get("/account/blocked").await, "bakery");
    team.ann.post(&answer, &[("text", "Late")]).await.assert_status(404);
    // Bo is blocked too, so nobody is left but those two.
    block(team.bo_id).await;
    team.ann.post(&answer, &[("text", "I bake")]).await;
    assert_eq!(logged("warning_answered").await, 1);
    Ok(())
}

/// What the file has of an organization that someone can't open is what it says.
#[laravel::test(app = create)]
async fn the_file_says_what_it_has_of_a_closed_organization(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut team = two(&app, "admin").await;
    let id = team.id;
    team.bo.reserve_for(id, "bakery").await;
    team.bo.invite(id, "member").await;
    warn(id, "bakery").await;
    let now = laravel::now().timestamp();
    db::table("owner_searches")
        .insert(values! {
            account_id: id, asked_by: uuid7(), asked_at: now, asks_admins: false, until: now,
        })
        .await?;
    db::table("accounts")
        .filter(col("id").eq(id))
        .update(values! { two_factor_since: now })
        .await?;
    let file: Value = serde_json::from_str(&team.bo.post("/account/data", &[]).await.text())?;
    let how_many = |what: &str| file[what].as_array().unwrap().len();
    assert_eq!((how_many("site_names"), how_many("site_name_warnings")), (0, 0));
    assert_eq!(
        (how_many("invitations"), how_many("organizations_that_need_an_owner")),
        (2, 1)
    );
    let left_out = file["left_out"].as_str().unwrap();
    for says in [
        "your role",
        "invitations that you made or used",
        "whether it needs an owner",
    ] {
        assert!(left_out.contains(says), "{left_out}");
    }
    Ok(())
}
