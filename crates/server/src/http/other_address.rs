//! What people see who open the site at another address than the one it's set up for.
//!
//! The framework refuses those requests, because a false address could end up in the links of an email. It says only
//! "Bad request", which helps nobody who has just installed the site and opens `127.0.0.1` instead of `localhost`.
//!
//! The address of a site on this computer tells a stranger nothing. That of a public one could: which site is on this
//! server, although it's behind another. So then only the log says it. The page never repeats what was asked for.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use laravel::config::Config;
use laravel::config::app::Environment;
use laravel::errors::Errors;
use laravel::http::Request;
use laravel::prelude::*;
use sha2::{Digest as _, Sha256};
use url::{Host, Url};

use crate::connections::redirects::leads_to_this_computer;
use crate::languages::Language;

/// In the page itself, because a file at this address is refused as well.
const STYLE: &str = include_str!("../../public/start.css");
static POLICY: LazyLock<String> = LazyLock::new(|| {
    let hash = BASE64_STANDARD.encode(Sha256::digest(STYLE));
    format!(
        "default-src 'none'; style-src 'sha256-{hash}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
});

/// The first time is enough. Programs that look for sites to break into ask for any address all day.
static SAID: AtomicBool = AtomicBool::new(false);

pub fn explain(errors: &mut Errors, config: &Config) {
    let app = &config.app;
    // There the framework refuses none.
    if matches!(app.env, Environment::Local | Environment::Testing) {
        return;
    }
    let address = app.url.clone();
    errors.respond(move |answer, _, request| {
        if answer.status() != StatusCode::BAD_REQUEST || is_ours(&request.host(), &address) {
            return answer;
        }
        if !SAID.swap(true, Ordering::Relaxed) {
            let asked: String = request.host().chars().take(100).collect();
            tracing::warn!(
                "Somebody opened the site at `{}` and was turned away, because APP_URL is `{address}`. If that should \
                 have worked, set APP_URL to the address that people open, and start the site again. A proxy in front \
                 of the site must pass that address on. This is only said once.",
                asked.escape_debug()
            );
        }
        if request.expects_json() {
            return answer;
        }
        page(request, &address).unwrap_or(answer)
    });
}

/// As the framework decides it: the site's own name, and those under it.
fn is_ours(asked: &str, address: &str) -> bool {
    let Ok(url) = Url::parse(address) else { return false };
    let Some(own) = url.host_str() else { return false };
    let asked = asked.to_ascii_lowercase();
    let is_under = || {
        asked
            .strip_suffix(own)
            .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
    };
    asked == own || (matches!(url.host(), Some(Host::Domain(_))) && is_under())
}

fn page(request: &Request, address: &str) -> Option<Response> {
    let language = Language::preferred(request.header("accept-language").unwrap_or_default());
    let shown = leads_to_this_computer(address).then_some(address);
    let page = view(
        "server::pages.other-address",
        data! { language => language.tag(), style => STYLE, address => shown },
    )
    .with_value("t", language.for_templates());
    let page = page
        .render()
        .inspect_err(|error| tracing::error!(%error, "no page about another address"));
    Some(
        page.ok()?
            .with_status(StatusCode::BAD_REQUEST)
            .with_headers([
                ("content-security-policy", POLICY.as_str()),
                ("referrer-policy", "no-referrer"),
                ("cache-control", "no-store"),
                ("x-robots-tag", "noindex"),
                ("vary", "accept-language"),
            ])
            .into_response(),
    )
}

#[cfg(test)]
mod tests {
    use super::is_ours;

    #[test]
    fn the_sites_own_names_are_known() {
        for (asked, address, ours) in [
            ("Example.com", "https://example.com", true),
            ("www.example.com", "https://example.com:8443/x", true),
            ("evilexample.com", "https://example.com", false),
            (".example.com", "https://example.com", false),
            ("127.0.0.1", "http://localhost:8000", false),
            ("1.127.0.0.1", "http://127.0.0.1", false),
            ("[::1]", "http://[::1]:8000", true),
            ("example.com", "nonsense", false),
        ] {
            assert_eq!(is_ours(asked, address), ours, "{asked} {address}");
        }
    }
}
