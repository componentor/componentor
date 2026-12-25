/// The browser and the system in a `User-Agent` header, as fixed words that a page translates.
///
/// Only these two words are stored. They're enough to recognize your own browser in a list, and
/// say far less about a person than the whole header does.
pub fn describe(user_agent: &str) -> (&'static str, &'static str) {
    // The order matters: most browsers also claim to be Chrome and Safari, and iPhones to be Macs.
    let first = |words: &[(&str, &'static str)]| {
        words
            .iter()
            .find(|(word, _)| user_agent.contains(word))
            .map_or("other", |(_, name)| name)
    };

    (
        first(&[
            ("Edg", "edge"),
            ("OPR/", "opera"),
            ("SamsungBrowser/", "samsung"),
            ("Firefox/", "firefox"),
            ("FxiOS/", "firefox"),
            ("Chrome/", "chrome"),
            ("CriOS/", "chrome"),
            ("Safari/", "safari"),
        ]),
        first(&[
            ("iPhone", "ios"),
            ("iPad", "ios"),
            ("Android", "android"),
            ("Windows", "windows"),
            ("Mac OS X", "macos"),
            ("CrOS", "chromeos"),
            ("Linux", "linux"),
        ]),
    )
}

#[cfg(test)]
mod tests {
    use super::describe;

    #[test]
    fn browsers_are_told_apart() {
        for (user_agent, expected) in [
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0",
                ("edge", "windows"),
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
                ("safari", "macos"),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/143.0.0.0 Mobile/15E148 Safari/604.1",
                ("chrome", "ios"),
            ),
            (
                "Mozilla/5.0 (Android 16; Mobile; rv:146.0) Gecko/146.0 Firefox/146.0",
                ("firefox", "android"),
            ),
            (
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36",
                ("chrome", "linux"),
            ),
            ("curl/8.7.1", ("other", "other")),
            ("", ("other", "other")),
        ] {
            assert_eq!(describe(user_agent), expected, "{user_agent}");
        }
    }
}
