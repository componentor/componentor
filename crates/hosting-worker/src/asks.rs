//! Asking the control plane how the sites should be.

use std::time::Duration;

use componentor_hosting_wire::{ADDRESS, HEADER, HOLDS_FOR, Key, LONGEST, Proof, Report, Wishes};
use reqwest::{Client, StatusCode, Url, redirect};
use tokio::time::{Instant, sleep_until};

use crate::keeper::Keeper;
use crate::{Driver, Result, Trouble, While as _, log, now};

/// The answer can wait this long on purpose, and gets some time on top for the way.
const PATIENCE: Duration = HOLDS_FOR.saturating_add(Duration::from_secs(20));

/// The least time from one question to the next, and the longest after several that failed.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct ControlPlane {
    client: Client,
    address: Url,
    key: Key,
}

impl ControlPlane {
    pub fn new(base: &Url, key: Key) -> Result<Self> {
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(PATIENCE)
            .user_agent("componentor-hosting")
            .build()
            .when("getting ready to ask the control plane")?;
        Ok(Self {
            client,
            address: base.join(ADDRESS).when("the address of the control plane")?,
            key,
        })
    }

    /// Say how the sites are, and hear how they should be.
    pub async fn ask(&self, report: &Report) -> Result<Wishes> {
        let doing = "asking the control plane";
        let body = serde_json::to_vec(report).when(doing)?;
        let mut once = [0; 16];
        getrandom::fill(&mut once).when(doing)?;
        let proof = Proof::of(&self.key, now(), once, &body);
        let request = self
            .client
            .post(self.address.clone())
            .header("content-type", "application/json");
        let mut response = request
            .header(HEADER, proof.as_str())
            .body(body)
            .send()
            .await
            .when(doing)?;
        if response.status() != StatusCode::OK {
            return Err(Trouble(format!(
                "{doing}: it answered {}. Do both have the same key, and the right time?",
                response.status().as_u16()
            )));
        }
        let given = response
            .headers()
            .get(HEADER)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let mut answer = Vec::new();
        while let Some(piece) = response.chunk().await.when(doing)? {
            answer.extend_from_slice(&piece);
            if answer.len() > LONGEST {
                return Err(Trouble(format!("{doing}: the answer is too long")));
            }
        }
        if !proof.answered().check(&self.key, &given, &answer) {
            return Err(Trouble(format!(
                "{doing}: somebody else answered, or changed the answer"
            )));
        }
        serde_json::from_slice(&answer).when(doing)
    }
}

/// Ask and work, for ever. It asks while it works: when something is done it stops waiting for an answer, and asks again
/// with what is new.
pub async fn forever<D: Driver>(control_plane: &ControlPlane, keeper: &mut Keeper<D>) {
    let mut wishes: Option<Wishes> = None;
    let mut pause = PAUSE;
    let mut last = Instant::now().checked_sub(PAUSE).unwrap_or_else(Instant::now);
    loop {
        let mut is_known = true;
        if let Some(wishes) = &wishes
            && let Err(trouble) = keeper.look(wishes, now()).await
        {
            log(&trouble);
            // Then the answer comes at once, and it looks again after a pause.
            is_known = false;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
        let knows = wishes.as_ref().filter(|_| is_known).map(Wishes::mark);
        let report = keeper.report(knows);
        let ask = async {
            sleep_until(last + pause).await;
            last = Instant::now();
            control_plane.ask(&report).await
        };
        tokio::select! {
            answer = ask => match answer {
                Ok(answer) => {
                    wishes = Some(answer);
                    if is_known {
                        pause = PAUSE;
                    }
                }
                Err(trouble) => {
                    log(&trouble);
                    pause = (pause * 2).min(LONGEST_PAUSE);
                }
            },
            () = keeper.one_done(now) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    use super::*;

    /// Answers one question, as `answer` says after it saw the proof and the body.
    async fn once(answer: impl Fn(&str, &[u8]) -> String) -> Result<Wishes> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap()).parse().unwrap();
        let control_plane = ControlPlane::new(&base, key()).unwrap();
        let report = Report::default();
        let serve = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut read = Vec::new();
            loop {
                stream.read_buf(&mut read).await.unwrap();
                let text = String::from_utf8_lossy(&read).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                if serde_json::from_str::<Report>(body).is_err() {
                    continue;
                }
                let proof = head
                    .lines()
                    .find_map(|line| line.strip_prefix("hosting-proof: "))
                    .unwrap();
                stream
                    .write_all(answer(proof, body.as_bytes()).as_bytes())
                    .await
                    .unwrap();
                break;
            }
        };
        tokio::join!(control_plane.ask(&report), serve).0
    }

    fn key() -> Key {
        "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"
            .parse()
            .unwrap()
    }

    fn respond(status: &str, proof: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{HEADER}: {proof}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn only_an_answer_from_whoever_has_the_key_counts() {
        let empty = r#"{"sites":[]}"#;
        let prove = |proof: &str, asked: &[u8], body: &str| {
            let keys = [key()];
            let (key, answered) = Proof::check(&keys, proof, now(), asked).unwrap();
            answered.prove(key, body.as_bytes())
        };
        let good = once(|proof, asked| respond("200 OK", &prove(proof, asked, empty), empty)).await;
        assert_eq!(good.unwrap(), Wishes::default());
        for bad in [
            once(|_, _| respond("200 OK", "", empty)).await,
            once(|proof, asked| respond("200 OK", &prove(proof, asked, "{}"), empty)).await,
            once(|proof, asked| respond("404 Not Found", &prove(proof, asked, empty), empty)).await,
            once(|proof, asked| respond("200 OK", &prove(proof, asked, "{}"), "{}")).await,
        ] {
            bad.unwrap_err();
        }
        let away = once(|_, _| "HTTP/1.1 302 Found\r\nlocation: /elsewhere\r\ncontent-length: 0\r\n\r\n".into()).await;
        assert!(away.unwrap_err().0.contains("302"));
    }
}
