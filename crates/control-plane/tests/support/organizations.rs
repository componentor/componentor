//! Organizations, made and joined through the pages.

use app::audit::By;
use app::people::{self, Asker};
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::TestResponse;

use super::providers::{Browser, Someone};
use super::staff::id_of;

pub fn page_of(id: Uuid) -> String {
    format!("/account/organizations/{id}")
}

/// The code in the link on a page.
pub fn code_in(page: &TestResponse) -> String {
    page.assert_ok();
    let text = page.text();
    let link = text.split("value=\"").find(|part| part.contains("/invitation#"));
    let link = link.expect("the page has a link").split('"').next().unwrap();
    link.split('#').nth(1).unwrap().to_owned()
}

/// The role of someone in an account, as it's stored.
pub async fn role_of(person: Uuid, account: Uuid) -> Option<String> {
    db::table("memberships")
        .filter(col("person_id").eq(person) & col("account_id").eq(account))
        .value("role")
        .await
        .unwrap()
}

/// A request of someone who is signed in now. Their round changes, so it's asked for each time.
pub async fn asker(someone: Someone) -> Asker {
    let person = people::find(id_of(someone.email).await).await.unwrap().unwrap();
    Asker {
        by: By {
            person: person.id,
            ip: [127, 0, 0, 1].into(),
        },
        round: person.session_round,
    }
}

impl Browser<'_> {
    /// Make an organization, and give its ID.
    pub async fn organize(&mut self, name: &str) -> Uuid {
        let answer = self.post("/account/organizations", &[("name", name)]).await;
        let to = answer.header("location").expect("it leads to its page");
        to.rsplit('/').next().unwrap().parse().expect("it was made")
    }

    pub async fn invite(&mut self, organization: Uuid, role: &str) -> TestResponse {
        self.post(&format!("{}/invitations", page_of(organization)), &[("role", role)])
            .await
    }

    /// Open a link and join.
    pub async fn join(&mut self, code: &str) -> TestResponse {
        self.post("/invitation", &[("code", code)])
            .await
            .assert_redirect_to("/invitation/opened");
        self.accept().await
    }

    /// Join with the invitation that is open.
    pub async fn accept(&mut self) -> TestResponse {
        let page = self.get("/invitation/opened").await;
        page.assert_ok();
        let text = page.text();
        let id = text.split("name=\"invitation\" value=\"").nth(1);
        let id = id.expect("the page has a button").split('"').next().unwrap().to_owned();
        self.post("/invitation/accept", &[("invitation", &id)]).await
    }

    /// Give a member another role.
    pub async fn give_role(&mut self, organization: Uuid, person: Uuid, role: &str) -> TestResponse {
        let path = format!("{}/members/{person}/role", page_of(organization));
        self.post(&path, &[("role", role)]).await
    }

    pub async fn take_out(&mut self, organization: Uuid, person: Uuid) -> TestResponse {
        let path = format!("{}/members/{person}/remove", page_of(organization));
        self.post(&path, &[]).await
    }

    pub async fn leave_it(&mut self, organization: Uuid) -> TestResponse {
        self.post(&format!("{}/leave", page_of(organization)), &[]).await
    }

    pub async fn demand_two_factor(&mut self, organization: Uuid, on: bool) -> TestResponse {
        let path = format!("{}/two-factor", page_of(organization));
        self.post(&path, &[("on", if on { "true" } else { "false" })]).await
    }

    /// Reserve a name for an account.
    pub async fn reserve_for(&mut self, account: Uuid, name: &str) -> TestResponse {
        let account = account.to_string();
        self.post("/account/names", &[("name", name), ("account", &account)])
            .await
    }
}
