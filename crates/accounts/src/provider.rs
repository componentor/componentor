use laravel::config::app::{App, Environment};
use laravel::config::session::{Driver, Session};
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::cookie::SameSite;
use laravel::crypt::{Cipher, Encrypter};
use laravel::foundation::ServiceProvider;
use laravel::lottery::Lottery;
use laravel::time::ToSpan;

use crate::http::short_cookies;
use crate::session::{self, DRIVER, UNUSED_FOR};
use crate::{Proxies, audit, proxies, rate_limits, second_step};

/// Adds everything here to an app: the session store, its settings, the encryption, the cookies' longest
/// life, the proxies that may say who a visitor is, and the hourly clean-up.
///
/// The rules in record 0003, Decisions 18 to 20, are fixed here, so no `SESSION_*` variable can weaken them
/// in one installation.
#[derive(Debug)]
pub struct Accounts {
    /// The name of the session's cookie. Two apps on one host, such as `localhost`, need two names.
    pub cookie: &'static str,
    /// Hears about each entry in the log, in the same transaction.
    pub listener: Option<audit::Listener>,
    /// Whether someone has a proof of who they are that only this app knows of, such as a password. It counts as much as
    /// a passkey: a login alone is no fresh check any more, and recovery codes stand in for it.
    pub other_proof: Option<second_step::OtherProof>,
}

impl ServiceProvider for Accounts {
    fn config(&self, config: &mut Config, env: &Env) {
        // Laravel finds the settings of a library named `app` by itself, and others when asked.
        config.discover(env!("CARGO_CRATE_NAME"), env);
        // AES-256-GCM, whatever `APP_CIPHER` says (record 0001, Decision 51). Laravel for Rust would
        // otherwise use AES-256-CBC wherever the variable is forgotten.
        config.app.cipher = Cipher::Aes256Gcm;
        config.session = session_settings(self.cookie, env);
    }

    fn register(&self, app: &mut Registrar) {
        app.sessions().extend(DRIVER, |app| async move {
            Ok(session::Store::new(Encrypter::from_config(&app.config().app)?))
        });

        // An address that can't be read stops the app, instead of trusting nobody silently.
        let trusted = app.config().section::<Proxies>().addresses();
        app.instance(audit::Listening(self.listener));
        app.instance(second_step::Other(self.other_proof));
        app.instance(proxies::Said::default());
        app.middleware().prepend(proxies::say_once);
        app.middleware().prepend(short_cookies);
        app.middleware().trust_proxies(&trusted);

        // What has ended or is too old to keep.
        let ticks = app.ticks();
        ticks
            .every(1.hour(), session::clean_up)
            .name("sessions:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), rate_limits::clean_up)
            .name("rate-limits:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), audit::clean_up)
            .name("audit-log:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
    }
}

/// `localhost` has no HTTPS, and a browser refuses the `__Host-` prefix without it. Anywhere else the cookie always needs
/// HTTPS, also when `APP_URL` is wrong. The prefix also means that no neighbour under the same domain, such as another
/// site that we run, can put its own session here.
fn is_plain(environment: &Environment, url: &str) -> bool {
    matches!(environment, Environment::Local | Environment::Testing) && !url.starts_with("https:")
}

fn session_settings(name: &str, env: &Env) -> Session {
    let app = App::from_env(env);
    let plain_http = is_plain(&app.env, &app.url);

    Session {
        driver: Driver::Custom(DRIVER.to_owned()),
        lifetime: UNUSED_FOR.into(),
        // The store encrypts by itself, always, and binds the content to its row.
        encrypt: false,
        // `sessions:clean-up` does this at fixed times instead.
        lottery: Lottery::odds(0, 1),
        cookie: if plain_http {
            name.to_owned()
        } else {
            format!("__Host-{name}")
        },
        path: "/".to_owned(),
        domain: None,
        secure: Some(!plain_http),
        http_only: true,
        same_site: SameSite::Lax,
        expire_on_close: false,
        ..Session::from_env(env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_developers_computer_has_a_cookie_without_the_prefix() {
        for (environment, url, expected) in [
            (Environment::Production, "https://bakery.example", false),
            (Environment::Production, "http://bakery.example", false),
            (Environment::Local, "https://bakery.example", false),
            (Environment::Local, "http://localhost:8000", true),
        ] {
            assert_eq!(is_plain(&environment, url), expected, "{url}");
        }
    }
}
