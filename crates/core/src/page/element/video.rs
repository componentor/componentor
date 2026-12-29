//! The addresses of videos. Only what is in the address of a video at a site we know is used, and the address of its
//! player is made here. So nobody can put another page in a frame on the site.

/// A video at one of the sites that a page can show it from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Video<'a> {
    YouTube(&'a str),
    /// With the second key that an unlisted one has.
    Vimeo(&'a str, Option<&'a str>),
}

impl<'a> Video<'a> {
    /// The video at `address`, as people copy it from their browser or from "Share".
    pub fn read(address: &'a str) -> Option<Self> {
        let rest = address
            .strip_prefix("https://")
            .or_else(|| address.strip_prefix("http://"))?;
        let rest = rest.split('#').next()?;
        let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
        let mut parts = place.split('/').filter(|part| !part.is_empty());
        let host = parts.next()?;
        let host = host
            .strip_prefix("www.")
            .or_else(|| host.strip_prefix("m."))
            .unwrap_or(host);
        let parts: Vec<&str> = parts.collect();
        match host {
            "youtube.com" | "youtube-nocookie.com" => {
                let id = match parts[..] {
                    ["watch"] => query.split('&').find_map(|pair| pair.strip_prefix("v="))?,
                    ["embed" | "shorts" | "live" | "v", id] => id,
                    _ => return None,
                };
                is_youtube(id).then_some(Self::YouTube(id))
            }
            "youtu.be" => match parts[..] {
                [id] if is_youtube(id) => Some(Self::YouTube(id)),
                _ => None,
            },
            "vimeo.com" => match parts[..] {
                [id] if is_number(id) => Some(Self::Vimeo(id, None)),
                [id, key] if is_number(id) && is_key(key) => Some(Self::Vimeo(id, Some(key))),
                _ => None,
            },
            "player.vimeo.com" => match parts[..] {
                ["video", id] if is_number(id) => {
                    let key = query.split('&').find_map(|pair| pair.strip_prefix("h="));
                    Some(Self::Vimeo(id, key.filter(|key| is_key(key))))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// What the site is called.
    pub const fn site(self) -> &'static str {
        match self {
            Self::YouTube(_) => "YouTube",
            Self::Vimeo(..) => "Vimeo",
        }
    }

    /// What is in its frame until somebody presses it: one link, as large as the frame, that opens the player there. It's
    /// seen through, so the element is what people see. A frame with the player itself would tell the other site about
    /// everyone who opens the page: `loading="lazy"` does nothing in a browser without scripts.
    pub fn cover(self) -> String {
        let (player, site) = (self.player().replace('&', "&amp;"), self.site());
        // Higher than any frame, which cuts the rest off.
        let area = r#"<svg width="100%" viewBox="0 0 3 4"><rect width="3" height="4" fill="none" pointer-events="all"/></svg>"#;
        format!(
            r#"<body marginwidth="0" marginheight="0"><a href="{player}" aria-label="{site}" referrerpolicy="strict-origin-when-cross-origin">{area}</a>"#
        )
    }

    /// The address of its player, which starts at once: somebody has pressed it already.
    pub fn player(self) -> String {
        match self {
            Self::YouTube(id) => format!("https://www.youtube-nocookie.com/embed/{id}?autoplay=1"),
            Self::Vimeo(id, None) => format!("https://player.vimeo.com/video/{id}?dnt=1&autoplay=1"),
            Self::Vimeo(id, Some(key)) => format!("https://player.vimeo.com/video/{id}?dnt=1&autoplay=1&h={key}"),
        }
    }
}

fn is_youtube(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn is_number(id: &str) -> bool {
    (1..=12).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_key(key: &str) -> bool {
    (1..=20).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_found_in_the_addresses_that_people_copy() {
        let youtube = "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1";
        for (address, player) in [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s", youtube),
            ("https://m.youtube.com/watch?list=x&v=dQw4w9WgXcQ#a", youtube),
            ("http://youtu.be/dQw4w9WgXcQ?si=abc", youtube),
            ("https://youtube.com/shorts/dQw4w9WgXcQ", youtube),
            ("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ", youtube),
            (
                "https://vimeo.com/76979871",
                "https://player.vimeo.com/video/76979871?dnt=1&autoplay=1",
            ),
            (
                "https://vimeo.com/76979871/8272103f6e",
                "https://player.vimeo.com/video/76979871?dnt=1&autoplay=1&h=8272103f6e",
            ),
            (
                "https://player.vimeo.com/video/76979871?h=8272103f6e&dnt=1",
                "https://player.vimeo.com/video/76979871?dnt=1&autoplay=1&h=8272103f6e",
            ),
        ] {
            assert_eq!(
                Video::read(address).map(Video::player).as_deref(),
                Some(player),
                "{address}"
            );
        }
    }

    #[test]
    fn nothing_else_is_a_video() {
        for address in [
            "",
            "javascript:alert(1)",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://evil.example/youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com@evil.example/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=\"><script>x",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ1",
            "https://www.youtube.com/@somebody",
            "https://youtu.be/dQw4w9WgXcQ/../../x",
            "https://vimeo.com/channels/staffpicks",
            "//vimeo.com/76979871",
            "https://player.vimeo.com/video/7697x",
        ] {
            assert_eq!(Video::read(address), None, "{address}");
        }
    }
}
