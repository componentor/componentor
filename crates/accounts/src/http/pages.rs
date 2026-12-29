use laravel::http::{HeaderValue, Next, Request, Response, header, middleware};

/// The page rules in record 0003, Decision 20: no scripts from other sites, never inside another
/// site, and never cached. A `blob:` is a picture that one of our own scripts has just made on the page.
///
/// A page that brings a policy of its own keeps it, such as the preview of a page, which has its whole look inside it.
#[middleware]
pub async fn account_page(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'self'; img-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        ));
    // The page that somebody builds is shown in a frame on the page around it, and says so itself.
    headers
        .entry(header::X_FRAME_OPTIONS)
        .or_insert(HeaderValue::from_static("DENY"));
    for (name, value) in [
        (header::CACHE_CONTROL, "no-store"),
        // The address of the page that a provider sends people back to holds a code.
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
