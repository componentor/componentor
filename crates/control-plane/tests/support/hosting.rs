//! A stand-in for the program that makes sites. It proves itself as the real one does, and does what is wished at once.

use componentor_hosting_wire::{HEADER, Key, Proof, Report, Seen, State, Wish, Wished, Wishes};
use laravel::Application;
use laravel::db::{self, col};
use laravel::str::{Uuid, uuid7};
use laravel::testing::{MakesHttpRequests as _, TestResponse};

use super::providers::Browser;

pub const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

/// Everyone can make sites, and more than one.
pub const HOSTING: [(&str, &str); 3] = [
    ("HOSTING_KEY", KEY),
    ("HOSTING_PEOPLE", "*"),
    ("HOSTING_SITES_EACH", "20"),
];

pub async fn proof(app: &Application, key: &str, body: &str) -> Proof {
    let key: Key = key.parse().unwrap();
    let now = app.scope(async || laravel::now().timestamp().as_second()).await;
    Proof::of(&key, now, *uuid7().as_bytes(), body.as_bytes())
}

pub async fn send(app: &Application, proof: &str, body: &str) -> TestResponse {
    let request = app.post("/hosting/wishes").header("content-type", "application/json");
    request.header(HEADER, proof).body(body.to_owned()).await
}

/// Say how some sites are, and hear how all should be.
pub async fn report(app: &Application, sites: Vec<Seen>) -> Vec<Wished> {
    let body = serde_json::to_string(&Report { sites, knows: None }).unwrap();
    let proof = proof(app, KEY, &body).await;
    let answer = send(app, proof.as_str(), &body).await;
    answer.assert_ok();
    let given = answer.header(HEADER).unwrap();
    assert!(
        proof
            .answered()
            .check(&KEY.parse().unwrap(), given, answer.text().as_bytes())
    );
    serde_json::from_str::<Wishes>(&answer.text()).unwrap().sites
}

pub const fn seen(site: &Wished, state: State) -> Seen {
    Seen {
        id: site.id,
        state,
        round: site.round,
        port: None,
        about: None,
    }
}

/// Everything that is wished comes true.
pub async fn work(app: &Application) {
    let wished = report(app, Vec::new()).await;
    let done = wished.iter().map(|site| {
        let state = match site.wish {
            Wish::Runs => State::Runs,
            Wish::Stopped => State::Stopped,
            Wish::Gone => State::Kept,
        };
        seen(site, state)
    });
    report(app, done.collect()).await;
}

pub async fn name_id(name: &str) -> Uuid {
    let id = db::table("site_names").filter(col("name").eq(name)).value("id").await;
    id.unwrap().expect("it's reserved")
}

impl Browser<'_> {
    /// Reserve a name and make a site with it, which then runs. Gives the address of the page.
    pub async fn makes(&mut self, name: &str) -> String {
        self.post("/account/names", &[("name", name)]).await.assert_status(303);
        let id = self.app.scope(async || name_id(name).await).await;
        let page = format!("/account/names/{id}");
        self.post(&format!("{page}/site"), &[("title", "Bakery"), ("language", "nb")])
            .await
            .assert_redirect_to(&page);
        work(self.app).await;
        page
    }
}
