//! Addresses that are too long to be a file.
//!
//! When no route has an address, the framework looks for a file with that name before it asks the site. A name can be
//! longer than a disk allows, and that is an error instead of a file that isn't there. So the end of a long
//! address is replaced by a byte that no text has: then nothing looks for a file, and every part of the site answers as it does to
//! any address that isn't there. Pages can have long addresses. They read [`path`](laravel::http::Request::path), which is
//! what was asked for whatever is done here.

use http::{Request, Uri};
use percent_encoding::percent_decode_str;

/// The longest name that disks allow, in bytes.
const LONGEST_NAME: usize = 255;
/// Shorter than any system allows for a file, with room for the folder that it's in.
const LONGEST: usize = 512;

/// For every request, before anything reads its address.
pub fn keep<B>(mut request: Request<B>) -> Request<B> {
    let path = request.uri().path();
    if is_short(path) {
        return request;
    }
    if let Some(uri) = no_file(request.uri()) {
        *request.uri_mut() = uri;
    }
    request
}

fn is_short(path: &str) -> bool {
    // What is encoded is longer than what it stands for.
    let length = |text| percent_decode_str(text).count();
    path.len() <= LONGEST_NAME || (length(path) <= LONGEST && path.split('/').all(|part| length(part) <= LONGEST_NAME))
}

fn no_file(uri: &Uri) -> Option<Uri> {
    // Not longer than before, because an address has a limit of its own.
    let path = uri.path();
    let kept = path.floor_char_boundary(path.len() - "%FF".len());
    let query = uri.query().map(|query| format!("?{query}")).unwrap_or_default();
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(format!("{}%FF{query}", &path[..kept]).parse().ok()?);
    Uri::from_parts(parts).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(uri: &str) -> String {
        keep(Request::builder().uri(uri).body(()).unwrap()).uri().to_string()
    }

    #[test]
    fn only_a_long_address_is_changed() {
        let (name, encoded) = ("a".repeat(255), "%C3%B8".repeat(127));
        for short in ["/", "/about?a=1", &format!("/{name}/{name}"), &format!("/{encoded}")] {
            assert_eq!(after(short), short);
        }
        for long in [
            format!("/{name}a"),
            format!("/{encoded}%C3%B8"),
            "/a".repeat(300),
            "/%2F".repeat(300),
            "/a".repeat(32_760),
        ] {
            let changed = format!("{}%FF?a=1", &long[..long.len() - 3]);
            assert_eq!(after(&format!("{long}?a=1")), changed);
        }
    }
}
