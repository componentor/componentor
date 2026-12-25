use laravel::http::{HeaderValue, Next, Request, Response, header, middleware};

use crate::session::AT_MOST;

/// Stops any cookie that would outlive a session, whatever code made it, such as Laravel's
/// "remember me" cookie of 400 days (record 0003, Decision 18). It runs outside everything else.
#[middleware]
pub async fn short_cookies(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if !response.headers().contains_key(header::SET_COOKIE) {
        return response;
    }

    let headers = response.headers_mut();
    let cookies: Vec<HeaderValue> = headers.get_all(header::SET_COOKIE).iter().cloned().collect();
    headers.remove(header::SET_COOKIE);
    for cookie in cookies {
        if is_short(&cookie) {
            headers.append(header::SET_COOKIE, cookie);
        } else {
            tracing::error!("a cookie that lasts longer than a session was not sent");
        }
    }
    response
}

/// Whether the browser forgets the cookie within the time a session may last, or when it closes.
/// A cookie with an end date must also give its lifetime, which every browser lets decide.
fn is_short(cookie: &HeaderValue) -> bool {
    let Ok(cookie) = std::str::from_utf8(cookie.as_bytes()) else {
        return false;
    };
    let mut has_end_date = false;
    let mut lifetimes = Vec::new();
    for attribute in cookie.split(';').skip(1) {
        let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
        match name.trim().to_ascii_lowercase().as_str() {
            "expires" => has_end_date = true,
            "max-age" => lifetimes.push(value.trim().parse::<i64>()),
            _ => {}
        }
    }
    let most = AT_MOST.as_secs().cast_signed();

    (!has_end_date || !lifetimes.is_empty())
        && lifetimes
            .iter()
            .all(|lifetime| lifetime.as_ref().is_ok_and(|seconds| *seconds <= most))
}

#[cfg(test)]
mod tests {
    use laravel::http::HeaderValue;

    use super::is_short;

    #[test]
    fn long_cookies_are_recognized_however_they_say_it() {
        for (cookie, expected) in [
            ("a=1", true),
            ("a=1; Path=/; Max-Age=0", true),
            ("a=1; Max-Age=1209600", true),
            ("a=1; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT", true),
            ("a=1; Max-Age=1209601", false),
            ("a=1; max-age = 34560000", false),
            ("a=1; Max-Age=60; Max-Age=34560000", false),
            ("a=1; Max-Age=soon", false),
            ("a=1; Expires=Thu, 01 Jan 2099 00:00:00 GMT", false),
        ] {
            assert_eq!(is_short(&HeaderValue::from_static(cookie)), expected, "{cookie}");
        }
        // One that can't be read could say anything.
        assert!(!is_short(&HeaderValue::from_bytes(b"a=\xff; Max-Age=60").unwrap()));
    }
}
