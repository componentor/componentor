//! Two copies of the app that change the same site at the same moment (record 0001, Decision 76, and record 0011).

use crate::support::copies::with_two_copies;
use crate::support::hosting::{HOSTING, name_id, report, seen, work};
use crate::support::providers::{ANN, Browser, honest};
use crate::support::stand_in::SETTINGS;
use app::session::hash;
use componentor_hosting_wire::{State, Wish};
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use serde_json::json;

fn hosts(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
        .with_envs(HOSTING)
        .with_env("HOSTING_MOST_SITES", "10")
}

#[tokio::test(flavor = "multi_thread")]
async fn one_site_for_a_name_and_one_use_of_a_code() -> laravel::Result<()> {
    with_two_copies(hosts, async |one, other| {
        let _http = one.scope(async || honest()).await;
        let mut ann = Browser::new(one);
        ann.sign_up("google", ANN).await;
        for round in 0..6 {
            let name = format!("bakery-{round}");
            ann.ip = [10, 0, 1, round].into();
            ann.post("/account/names", &[("name", &name)]).await;
            let page = one
                .scope(async || format!("/account/names/{}", name_id(&name).await))
                .await;
            // Two tabs that press the button at once.
            let (mut first, mut second) = (ann.through(one), ann.through(other));
            let (path, form) = (format!("{page}/site"), [("title", "Bakery")]);
            let (a, b) = tokio::join!(first.post(&path, &form), second.post(&path, &form));
            a.assert_redirect_to(&page);
            b.assert_redirect_to(&page);
            work(other).await;
            let wished = report(one, Vec::new()).await;
            let ours: Vec<_> = wished.iter().filter(|site| site.name == name).collect();
            assert_eq!(ours.len(), 1);

            // A code that two servers bring at once is good for one of them.
            let site = ours[0].id;
            let state = "abcdefghijklmnopqrstuvwxyz";
            let asks = format!("/account/sites/{site}/sign-in?challenge={}&state={state}", hash("s"));
            let back = ann.get(&asks).await;
            let to = back.header("location").unwrap();
            let code = to.split("code=").nth(1).unwrap().split('&').next().unwrap();
            let body = json!({ "site": site, "code": code, "secret": "s" }).to_string();
            let exchange =
                async |app: &Application| app.post("/hosting/sign-ins").body(body.clone()).await.status().as_u16();
            let mut answers = <[u16; 2]>::from(tokio::join!(exchange(one), exchange(other)));
            answers.sort_unstable();
            assert_eq!(answers, [200, 404]);

            // Stopped and deleted at once, it ends as one of them, and each change counts once.
            let (stop, delete) = (format!("{page}/site/stop"), format!("{page}/site/delete"));
            tokio::join!(first.post(&stop, &[]), second.post(&delete, &[]));
            let wished = report(one, Vec::new()).await;
            let now = wished.iter().find(|one| one.id == site).unwrap();
            assert_eq!(now.wish, Wish::Gone);
            assert!((2..=3).contains(&now.round), "{}", now.round);
            // Its backup is erased, so it takes no room.
            report(one, vec![seen(now, State::Nothing)]).await;
        }
        let logged = one
            .scope(async || {
                db::table("audit_log")
                    .filter(col("action").eq("site_made"))
                    .count()
                    .await
            })
            .await;
        assert_eq!(logged.unwrap(), 6);
    })
    .await
}
