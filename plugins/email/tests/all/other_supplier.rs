//! Another package adds a supplier, with nothing but what everyone can use.

use componentor_email::{
    Abilities, Checked, Context, Host, Kind, Method, NetworkError, Outcome, Problem, Request, Secret, Sender, Setting,
    Settings, Supplier, Suppliers, Surroundings, Wrong,
};
use serde_json::json;

use crate::stand_in::{Certificate, PATIENT, Reply, Web};
use crate::{message, values};

const HOST: &str = "api.pigeon.example";

struct Pigeon {
    /// Where it tries to go.
    to: &'static str,
}

#[async_trait::async_trait]
impl Supplier for Pigeon {
    fn slug(&self) -> &'static str {
        "pigeon"
    }

    fn name(&self) -> &'static str {
        "Pigeon"
    }

    fn settings(&self) -> &'static [Setting] {
        &[Setting {
            key: "token",
            label: "Token",
            kind: Kind::Secret,
            required: true,
        }]
    }

    fn hosts(&self, _: &Settings) -> Vec<Host> {
        vec![Host::https(HOST)]
    }

    fn abilities(&self, _: &Settings) -> Abilities {
        Abilities {
            delivers: true,
            reports_failures: false,
            forgets: false,
            skips_repeats: true,
        }
    }

    async fn send(&self, context: &Context<'_>, message: &Checked) -> Outcome {
        let request = Request {
            method: Method::Post,
            host: self.to,
            path: &["send"],
            headers: vec![
                ("x-token", context.settings.secret("token").unwrap().clone()),
                ("idempotency-key", Secret::new(message.id.as_str())),
            ],
            json: Some(json!({ "to": message.to.email })),
        };
        let body = match context.network.request(request).await {
            Ok(response) => response.body().await,
            Err(error) => Err(error),
        };
        match body {
            Ok(body) => Outcome::Accepted {
                id: String::from_utf8(body).ok(),
            },
            Err(error) => Outcome::TryAgain {
                after: None,
                maybe_sent: error.may_have_arrived(),
                reason: error.into(),
            },
        }
    }
}

async fn send(to: &'static str, web: &Web) -> Outcome {
    let suppliers = Suppliers::ours().with(Pigeon { to });
    let surroundings = Surroundings {
        development: false,
        stand_in: Some(web.stand_in(PATIENT)),
    };
    let sender = Sender::open(&suppliers, "pigeon", &values(&[("token", "SECRET")]), surroundings).unwrap();
    sender.forget("ann@example.org").await.unwrap();
    sender.send(&message()).await
}

fn lost(error: NetworkError, maybe_sent: bool) -> Outcome {
    Outcome::TryAgain {
        after: None,
        maybe_sent,
        reason: Problem::Network(error).into(),
    }
}

#[tokio::test]
async fn it_works_as_ours_do() {
    let web = Web::start(Certificate::of(HOST), vec![Reply::with(200, "", "p-1")]).await;
    assert_eq!(send(HOST, &web).await, Outcome::Accepted { id: Some("p-1".into()) });
    assert_eq!(web.asked()[0].headers["idempotency-key"], "0197-abc");
}

#[tokio::test]
async fn it_reaches_no_host_but_its_own() {
    let web = Web::start(Certificate::of(HOST), vec![Reply::status(200)]).await;
    for other in [
        "localhost",
        "api.sendgrid.com",
        "api.pigeon.example/x",
        "API.pigeon.example",
        "",
    ] {
        assert_eq!(
            send(other, &web).await,
            lost(NetworkError::NotAllowed, false),
            "{other}"
        );
    }
    assert!(web.asked().is_empty());
}

#[tokio::test]
async fn an_answer_without_end_is_cut() {
    let web = Web::start(
        Certificate::of(HOST),
        vec![Reply::Endless("HTTP/1.1 200 OK\r\n\r\n".into())],
    )
    .await;
    assert_eq!(send(HOST, &web).await, lost(NetworkError::TooLong, true));
}

#[test]
fn a_supplier_that_isnt_there_cant_be_chosen() {
    let error = Sender::open(&Suppliers::ours(), "pigeon", &values(&[]), Surroundings::default()).unwrap_err();
    assert_eq!(error.wrong, Wrong::Unknown);
    let twice = Suppliers::ours().with(Pigeon { to: HOST }).with(Pigeon { to: HOST });
    assert_eq!(format!("{twice:?}"), r#"["sendgrid", "smtp", "log", "pigeon"]"#);
}
