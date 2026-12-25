/// Where to send someone after signing in, if `wanted` is a path on this site. Anything else could
/// lead a person who has just signed in to another site (record 0003, Decision 20).
#[must_use]
pub fn return_path(wanted: &str) -> Option<&str> {
    // Browsers read `//host` and `/\host` as another site, and skip tabs and line breaks.
    let is_ours = wanted.starts_with('/')
        && !wanted.starts_with("//")
        && !wanted.contains('\\')
        && !wanted.chars().any(char::is_control);
    is_ours.then_some(wanted)
}

#[cfg(test)]
mod tests {
    use super::return_path;

    #[test]
    fn only_our_own_paths_are_followed() {
        for ours in [
            "/",
            "/account",
            "/account?tab=names#top",
            "/a//b",
            "/?next=https://example.com",
        ] {
            assert_eq!(return_path(ours), Some(ours));
        }
        for other in [
            "",
            "account",
            "https://example.com",
            "//example.com",
            "///example.com",
            "/\\example.com",
            "\\/example.com",
            "/\t/example.com",
            "/\n/example.com",
            " //example.com",
            "javascript:alert(1)",
        ] {
            assert_eq!(return_path(other), None, "{other:?}");
        }
    }
}
