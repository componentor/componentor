//! The maps of other websites, as HTML. The address of a map is made here, of what somebody wrote, so nobody can put another
//! page in the frame.
//!
//! As with a [video](super::element::Video), nothing is asked for before somebody presses it, unless whoever builds the page has
//! chosen that the map shows at once.

use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::element::cover_of;
use super::render::escape_all;

/// How close a map is when nobody has said it. Streets have their names there.
const USUAL_ZOOM: u64 = 15;
/// How many points on the screen OpenStreetMap is asked to have room for. It goes as close as a frame of this size can be, so
/// one between this and twice as large gets the zoom that was asked for.
const ROOM: f64 = 320.0;
/// How many points wide the world is at zoom 0.
const WORLD: f64 = 256.0;

/// What the element says around a map, in the language of the page.
pub(super) struct MapWords<'a> {
    pub show: &'a str,
    pub from: &'a str,
    pub none: &'a str,
    pub needs_coordinates: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    OpenStreetMap,
    Google,
}

impl From {
    const fn name(self) -> &'static str {
        match self {
            Self::OpenStreetMap => "OpenStreetMap",
            Self::Google => "Google Maps",
        }
    }

    const fn outside(self) -> &'static str {
        match self {
            Self::OpenStreetMap => "https://www.openstreetmap.org",
            Self::Google => "https://www.google.com",
        }
    }

    /// The address of the map. `None` when it can't find the place.
    fn player(self, place: &str, zoom: u64) -> Option<String> {
        let site = self.outside();
        let Some((north, east)) = coordinates(place) else {
            // Only Google looks up an address.
            return (self == Self::Google).then(|| format!("{site}/maps?q={}&z={zoom}&output=embed", encoded(place)));
        };
        Some(match self {
            Self::Google => format!("{site}/maps?q={north},{east}&z={zoom}&output=embed"),
            Self::OpenStreetMap => {
                let [low, left, high, right] = around(north, east, zoom);
                format!(
                    "{site}/export/embed.html?bbox={left:.6}%2C{low:.6}%2C{right:.6}%2C{high:.6}&layer=mapnik&marker={north}%2C{east}"
                )
            }
        })
    }
}

/// The south, west, north and east of what is seen around a place.
fn around(north: f64, east: f64, zoom: u64) -> [f64; 4] {
    let zoom = i32::try_from(zoom).unwrap_or_default();
    let wide = 360.0 * ROOM / WORLD / 2_f64.powi(zoom) / 2.0;
    // On the map, a degree north is longer the farther it is from the equator.
    let high = wide * north.to_radians().cos();
    [
        (north - high).max(-85.0),
        (east - wide).max(-180.0),
        (north + high).min(85.0),
        (east + wide).min(180.0),
    ]
}

/// The two numbers in a text such as `59.9109, 10.7523`.
fn coordinates(place: &str) -> Option<(f64, f64)> {
    let (north, east) = place.split_once(',')?;
    let number = |text: &str, most: f64| {
        let text = text.trim();
        let is_plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit() || b".-".contains(&byte));
        let number = text.parse::<f64>().ok().filter(|_| is_plain)?;
        (number.abs() <= most).then_some(number)
    };
    Some((number(north, 85.0)?, number(east, 180.0)?))
}

/// A text as a part of an address.
fn encoded(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            found.push(char::from(byte));
        } else {
            let _ = write!(found, "%{byte:02X}");
        }
    }
    found
}

/// Write the map, and give the website that it's from when the page asks it for something. Where somebody `builds`, nobody asks.
pub(super) fn write(
    props: &Map<String, Json>,
    words: &MapWords<'_>,
    builds: bool,
    html: &mut String,
) -> Option<&'static str> {
    let said = |name: &str| props.get(name).and_then(Json::as_str).unwrap_or_default().trim();
    let (place, title) = (said("address"), said("title"));
    let from = match said("from") {
        "google" => From::Google,
        _ => From::OpenStreetMap,
    };
    if place.is_empty() {
        if builds {
            sign(words.none, "", html);
        }
        return None;
    }
    let zoom = props.get("zoom").and_then(Json::as_u64).unwrap_or(USUAL_ZOOM);
    let Some(player) = from.player(place, zoom) else {
        // The place is still told, and where to look it up.
        if builds {
            sign(place, words.needs_coordinates, html);
        } else {
            let _ = write!(
                html,
                "<p>{PIN}<a href=\"{}/search?query={}\" rel=\"noopener\">",
                from.outside(),
                encoded(place)
            );
            escape_all(place, html);
            html.push_str("</a></p>");
        }
        return None;
    };
    let shows = if title.is_empty() { words.show } else { title };
    let is_at_once = said("shows") == "at-once";
    if builds || !is_at_once {
        sign(shows, &format!("{} {}", words.from, from.name()), html);
    }
    if builds {
        return None;
    }
    html.push_str("<iframe ");
    if is_at_once {
        html.push_str("loading=\"lazy\" referrerpolicy=\"strict-origin-when-cross-origin\" src=\"");
        escape_all(&player, html);
    } else {
        html.push_str("scrolling=\"no\" srcdoc=\"");
        escape_all(&cover_of(&player, from.name()), html);
    }
    html.push_str("\" title=\"");
    escape_all(shows, html);
    html.push_str("\" sandbox=\"allow-scripts allow-same-origin allow-popups\" allowfullscreen=\"\"></iframe>");
    Some(from.outside())
}

const PIN: &str = "<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M12 21c-4.500-5-6.500-8.200-6.500-11.200a6.500 6.500 0 0 1 13 0c0 3-2 6.200-6.500 11.200ZM12 7.500a2.300 2.300 0 1 0 0 4.600a2.300 2.300 0 1 0 0-4.600Z\"></path></svg>";

/// What is where the map comes.
fn sign(first: &str, second: &str, html: &mut String) {
    let _ = write!(html, "<p aria-hidden=\"true\">{PIN}<span>");
    escape_all(first, html);
    html.push_str("</span>");
    if !second.is_empty() {
        html.push_str("<small>");
        escape_all(second, html);
        html.push_str("</small>");
    }
    html.push_str("</p>");
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{MapWords, coordinates, write};

    fn map(props: &Json, builds: bool) -> (String, Option<&'static str>) {
        let words = MapWords {
            show: "Show the map",
            from: "Comes from",
            none: "Write where",
            needs_coordinates: "Needs coordinates",
        };
        let mut html = String::new();
        let outside = write(props.as_object().unwrap(), &words, builds, &mut html);
        (html, outside)
    }

    #[test]
    fn coordinates_are_two_numbers_on_the_map() {
        assert_eq!(coordinates("59.9109, 10.7523"), Some((59.9109, 10.7523)));
        assert_eq!(coordinates(" -33.9,18.4 "), Some((-33.9, 18.4)));
        for other in [
            "",
            "59.9",
            "59.9 10.7",
            "Street 1, Oslo",
            "91, 0",
            "0, 181",
            "NaN, 1",
            "1, inf",
            "1, 2, 3",
            "1e1, 2",
        ] {
            assert_eq!(coordinates(other), None, "{other}");
        }
    }

    #[test]
    fn a_map_asks_nobody_until_somebody_wants_it() {
        let (html, outside) = map(&json!({ "address": "59.9109, 10.7523" }), false);
        assert!(!html.contains(" src="), "{html}");
        assert!(html.contains("srcdoc=\"&lt;body"), "{html}");
        assert!(
            html.contains("https://www.openstreetmap.org/export/embed.html?bbox="),
            "{html}"
        );
        assert!(html.contains("marker=59.9109%2C10.7523"), "{html}");
        assert_eq!(outside, Some("https://www.openstreetmap.org"));
        let (html, _) = map(&json!({ "address": "59.9109, 10.7523", "shows": "at-once" }), false);
        assert!(
            html.contains(" src=\"https://www.openstreetmap.org/") && !html.contains("srcdoc"),
            "{html}"
        );
        // Whoever builds asks nobody either.
        for shows in ["asked", "at-once"] {
            let (html, outside) = map(&json!({ "address": "1, 2", "shows": shows }), true);
            assert!(!html.contains("<iframe") && html.contains("Show the map"), "{html}");
            assert_eq!(outside, None);
        }
    }

    #[test]
    fn an_address_stays_an_address() {
        let google = |address: &str| {
            map(
                &json!({ "address": address, "from": "google", "shows": "at-once", "zoom": 12 }),
                false,
            )
            .0
        };
        let html = google("Øvre gate 1, Oslo");
        assert!(
            html.contains("https://www.google.com/maps?q=%C3%98vre%20gate%201%2C%20Oslo&amp;z=12&amp;output=embed\""),
            "{html}"
        );
        let html = google("x\"><script>&z=1#?");
        assert!(html.contains("q=x%22%3E%3Cscript%3E%26z%3D1%23%3F&amp;z=12"), "{html}");
        // OpenStreetMap can't look one up, so people get the address and where to do it.
        let (html, outside) = map(&json!({ "address": "<b>1</b>" }), false);
        assert!(
            html.contains("search?query=%3Cb%3E1%3C%2Fb%3E\"") && html.contains(">&lt;b&gt;1&lt;"),
            "{html}"
        );
        assert_eq!(outside, None);
        assert!(map(&json!({ "address": "Oslo" }), true).0.contains("Needs coordinates"));
        assert!(map(&json!({}), false).0.is_empty());
        assert!(map(&json!({}), true).0.contains("Write where"));
    }
}
