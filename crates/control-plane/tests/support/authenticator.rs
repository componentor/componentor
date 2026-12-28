//! A browser with a device that has passkeys, on this app's pages.

use laravel::testing::TestResponse;
use serde_json::Value;

pub use componentor_accounts::testing::device::{Device, code, code_at};

use super::providers::Browser;

/// The codes that turn on two-factor sign-in.
pub const TURN_ON: &str = "/account/two-factor/codes";
/// Recovery codes, and nothing else.
pub const RECOVERY: &str = "/account/recovery-codes";

impl Browser<'_> {
    /// What `the passkey script` asks before it asks the device.
    pub async fn ask(&mut self, purpose: &str) -> Value {
        let response = self.post("/sign-in/passkey", &[("for", purpose)]).await;
        response.assert_ok();
        serde_json::from_str(&response.text()).unwrap()
    }

    pub async fn reply(&mut self, reply: &Value) -> TestResponse {
        self.post("/sign-in/passkey/answer", &[("reply", &reply.to_string())])
            .await
    }

    pub async fn use_passkey(&mut self, device: &Device, purpose: &str) -> TestResponse {
        let options = self.ask(purpose).await;
        assert!(options["publicKey"].is_object(), "{options}");
        self.reply(&device.answer(&options)).await
    }

    pub async fn ask_for_new(&mut self) -> Value {
        let response = self.post("/account/passkeys/ask", &[]).await;
        response.assert_ok();
        serde_json::from_str(&response.text()).unwrap()
    }

    pub async fn keep_passkey(&mut self, reply: &Value, name: &str) -> TestResponse {
        self.post("/account/passkeys", &[("reply", &reply.to_string()), ("name", name)])
            .await
    }

    pub async fn add_passkey(&mut self, device: &mut Device, name: &str) {
        let options = self.ask_for_new().await;
        let reply = device.make(&options);
        let kept = self.keep_passkey(&reply, name).await;
        let to = kept.header("location").unwrap_or_default();
        assert!(["/account/security", RECOVERY].contains(&to), "{to}");
    }

    /// The new codes at [`TURN_ON`] or [`RECOVERY`].
    pub async fn see_codes(&mut self, address: &str) -> Vec<String> {
        let page = self.get(address).await;
        page.assert_ok();
        let text = page.text();
        let list = text.split("<ul class=\"codes\"").nth(1).unwrap();
        let list = list.split("</ul>").next().unwrap();
        list.split("<li>")
            .skip(1)
            .map(|item| item.split('<').next().unwrap().to_owned())
            .collect()
    }

    pub async fn save_codes(&mut self, address: &str) -> Vec<String> {
        let codes = self.see_codes(address).await;
        self.post(address, &[("code", &codes[3])])
            .await
            .assert_redirect_to("/account/security");
        codes
    }

    /// Scan the QR code. Gives the secret.
    pub async fn scan(&mut self) -> String {
        let page = self.get("/account/two-factor/app").await;
        page.assert_ok();
        let text = page.text();
        let key = text.split("<p class=\"key\">").nth(1).unwrap();
        key.split('<').next().unwrap().replace(' ', "")
    }

    /// Turn on two-factor sign-in with an app. The app's code for now is used up. Gives the secret and
    /// the recovery codes.
    pub async fn turn_on(&mut self) -> (String, Vec<String>) {
        let secret = self.scan().await;
        self.post(
            "/account/two-factor/app",
            &[("code", &self.app.scope(async || code(&secret, 0)).await)],
        )
        .await
        .assert_redirect_to(TURN_ON);
        (secret, self.save_codes(TURN_ON).await)
    }

    pub async fn second_step(&mut self, code: &str) -> TestResponse {
        self.post("/sign-in/second-step", &[("code", code)]).await
    }
}
