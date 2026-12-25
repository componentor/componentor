use laravel::config::app::App;
use laravel::http::{Next, Request, Response, middleware};

/// Whether an app can promise that it's always reached with HTTPS: in production, and at an `https://` address.
#[must_use]
pub fn promises_https(app: &App) -> bool {
    app.env.is_production() && app.url.starts_with("https://")
}

/// Tells browsers to use only HTTPS for this host for a year. Subdomains aren't included, because
/// they may be served by something else.
///
/// An app adds it only when it [`promises_https`].
#[middleware]
pub async fn strict_transport_security(request: Request, next: Next) -> Response {
    next.run(request)
        .await
        .with_header("strict-transport-security", "max-age=31536000")
}
