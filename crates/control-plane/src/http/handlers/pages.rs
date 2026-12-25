//! The pages of the public website at componentor.com.

use std::sync::Arc;

use laravel::config::config;
use laravel::{prelude::*, resolve};

use super::assets::ASSETS;
use crate::config::analytics::Analytics;
use crate::guide::{Facts, Page};
use crate::sign_in::Providers;

/// Everything comes from this origin. Nothing else may load, frame the page or submit forms.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; \
    script-src 'self'; \
    style-src 'self'; \
    font-src 'self'; \
    img-src 'self' data:; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The same with Google Analytics: scripts also from Google Tag Manager, and reports to Google's collectors. The page
/// loads it only after the visitor agrees.
const WITH_ANALYTICS: &str = "default-src 'none'; \
    script-src 'self' https://www.googletagmanager.com; \
    style-src 'self'; \
    font-src 'self'; \
    img-src 'self' data: https://*.google-analytics.com https://*.googletagmanager.com https://*.g.doubleclick.net https://www.google.com; \
    connect-src https://*.google-analytics.com https://*.analytics.google.com https://*.googletagmanager.com https://*.g.doubleclick.net https://www.google.com; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// `facts` are about what people can download, once there is something.
pub async fn home(facts: Option<Arc<Facts>>) -> laravel::Result<Response> {
    page("site::pages.home", Some("/"), StatusCode::OK, facts.as_deref(), None).await
}

pub async fn download(facts: Option<Arc<Facts>>) -> laravel::Result<Response> {
    let name = if facts.is_some() {
        "site::pages.download"
    } else {
        "site::pages.download-not-yet"
    };
    page(name, Some("/download"), StatusCode::OK, facts.as_deref(), None).await
}

pub async fn guide(guide: Arc<Page>) -> laravel::Result<Response> {
    page(
        "site::pages.guide",
        Some(guide.address),
        StatusCode::OK,
        None,
        Some(&guide),
    )
    .await
}

/// A real 404, so crawlers don't list it.
pub async fn not_found() -> laravel::Result<Response> {
    page("site::pages.not-found", None, StatusCode::NOT_FOUND, None, None).await
}

/// `path` is the page's canonical address, or `None` for a page search engines shouldn't list.
async fn page(
    name: &str,
    path: Option<&str>,
    status: StatusCode,
    facts: Option<&Facts>,
    guide: Option<&Page>,
) -> laravel::Result<Response> {
    // The terms and the policy exist only when people can sign in, like in `routes::web`.
    let has_terms = !resolve::<Providers>().await?.is_empty();
    let analytics = config().section::<Analytics>().id.clone();
    let policy = if analytics.is_some() {
        WITH_ANALYTICS
    } else {
        CONTENT_SECURITY_POLICY
    };
    let html = view(
        name,
        data! { path, has_terms, analytics, assets => &*ASSETS, facts, guide },
    )
    .render()?;
    let length = html.as_str().len().to_string();
    Ok(html
        .with_status(status)
        .with_headers([
            ("content-security-policy", policy),
            ("referrer-policy", "strict-origin-when-cross-origin"),
            ("cache-control", "public, max-age=300"),
            // The router adds it too, but not to a page that stands in for a staff page.
            ("content-length", length.as_str()),
        ])
        .into_response())
}
