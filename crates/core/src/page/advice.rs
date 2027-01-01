//! What could be better on a page, for whoever makes it: people and AI tools (record 0005, decisions 34 and 38).
//!
//! It never stops anybody. It's what can be told from the page and the design alone, without a browser: what is missing,
//! the order of the headings, whether texts can be read on what is behind them, and what is wider than a phone. How it
//! looks is still for somebody to see.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::style::{Fill, Shade};
use super::{BlockId, Element, Lacks, NamedStyle, Page, element, folding, motion, style};
use crate::css;
use crate::design::{Color, Design};

/// The most texts that a page should have different sizes of.
const MOST_SIZES: usize = 5;
/// How much text and what is behind it must differ, and how much is enough for large text (WCAG 2.2, 1.4.3).
const ENOUGH: f64 = 4.5;
const ENOUGH_FOR_LARGE: f64 = 3.0;
/// From this size on, in pixels, text is large.
const LARGE: f64 = 24.0;
/// The width of the smallest phones, in pixels.
const PHONE: f64 = 320.0;

/// Something that could be better.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advice {
    /// The element that it's about. None for the page.
    pub element: Option<BlockId>,
    /// What it's about, in one word: `name`, `description`, `words`, `title`, `headings`, `empty`, `contrast`, `sizes`, `width` or `motion`.
    pub about: &'static str,
    /// What to do about it.
    pub says: String,
}

impl Advice {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "element": self.element.map(|id| id.to_string()), "about": self.about, "says": self.says })
    }
}

impl Page {
    /// What could be better, first what people who listen to the page would miss.
    #[must_use]
    pub fn advice(&self, design: &Design) -> Vec<Advice> {
        let mut all: Vec<Advice> = self
            .reminders()
            .iter()
            .map(|one| {
                let json = one.to_json();
                Advice {
                    element: Some(one.element),
                    about: match one.lacks {
                        Lacks::Name(_) => "name",
                        Lacks::Description => "description",
                        Lacks::Words(_) => "words",
                    },
                    says: json["says"].as_str().unwrap_or_default().to_owned(),
                }
            })
            .collect();
        self.headings(&mut all);
        let mut looking = Looking {
            design,
            all: &mut all,
            sizes: BTreeSet::new(),
            pictures: BTreeSet::new(),
        };
        for element in &self.root {
            looking.at(element, &Around::default());
        }
        let sizes = looking.sizes.len();
        for element in self.elements() {
            let moves = element.css().filter(|_| element.is_known()).is_some_and(|text| {
                css::read(text, style::place_of(&element.ty, "k"), &|_| None).is_ok_and(|sheet| sheet.moves_for_all)
            });
            if moves {
                let says = "this CSS moves something for everybody. Put that in \
                            `@media (prefers-reduced-motion: no-preference) { … }`, so that nobody who has asked for less motion gets it";
                all.push(advice(element, "motion", says.into()));
            }
        }
        if sizes > MOST_SIZES {
            all.push(Advice {
                element: None,
                about: "sizes",
                says: format!("the page has texts in {sizes} chosen sizes. It looks calmer with {MOST_SIZES} or fewer"),
            });
        }
        all
    }

    /// One title, and no level that is left out.
    fn headings(&self, all: &mut Vec<Advice>) {
        // The title of the entry is shown above a page that has none of its own.
        let mut before = u64::from(!self.has_title());
        let mut titles = 0;
        // The parts of an accordion have headings too, and it says which level they are.
        let accordions = self
            .elements()
            .filter(|one| one.is_known() && one.ty == element::ACCORDION);
        let folded: BTreeMap<_, _> = accordions
            .flat_map(|accordion| {
                let level = folding::level(&accordion.props);
                accordion.children().map(move |part| (part.id, level))
            })
            .collect();
        for element in self.elements().filter(|one| one.is_known()) {
            let level = match folded.get(&element.id) {
                Some(level) => *level,
                None if element.ty == element::HEADING => {
                    element.props.get("level").and_then(Json::as_u64).unwrap_or(2)
                }
                None => continue,
            };
            titles += usize::from(level == 1);
            if titles > 1 && level == 1 {
                let says = "a page has one heading of level 1, its title. Make this level 2".into();
                all.push(advice(element, "title", says));
            } else if level > before + 1 {
                let right = before + 1;
                let says = format!(
                    "the heading goes from level {before} to {level}. Make it {right}, and choose its size with `fontSize`"
                );
                all.push(advice(element, "headings", says));
            }
            before = level;
        }
    }
}

const fn advice(element: &Element, about: &'static str, says: String) -> Advice {
    Advice {
        element: Some(element.id),
        about,
        says,
    }
}

/// What an element has from those around it, on every width.
#[derive(Debug, Clone, Default)]
struct Around {
    /// For each width, the color of the text and the one behind it, and which of light and dark was chosen.
    widths: [Colors; 3],
}

/// Something behind a text.
#[derive(Debug, Clone, PartialEq)]
enum Surface {
    Color(String),
    Fill(Fill),
    /// A picture or a video of the element, of which so much is seen, from 0 to 1. Nobody knows its colors here.
    Picture(BlockId, f64),
}

/// The most colors to count with of what is behind a text.
const MOST_COLORS: usize = 32;

impl Colors {
    /// The colors that the surfaces can have together somewhere, in light or in dark.
    fn grounds(&self, design: &Design, is_dark: bool) -> Vec<Color> {
        let mut grounds: Vec<Color> = Vec::new();
        let over = |grounds: &[Color], colors: &[(Color, f64)]| -> Vec<Color> {
            let mixed = grounds.iter().flat_map(|ground| {
                colors
                    .iter()
                    .filter_map(|(color, part)| ground.with_over(*color, *part))
            });
            let mut mixed: Vec<Color> = mixed.collect();
            mixed.sort_by_key(|color| color.lightness());
            mixed.dedup();
            // The lightest and the darkest are always among those that stay.
            let last = mixed.len().saturating_sub(1);
            if last < MOST_COLORS {
                return mixed;
            }
            (0..MOST_COLORS)
                .map(|index| mixed[index * last / (MOST_COLORS - 1)])
                .collect()
        };
        for surface in &self.behind {
            match surface {
                Surface::Color(name) => {
                    let Some(color) = design.color(name, is_dark) else {
                        continue;
                    };
                    grounds = if color.is_opaque() || grounds.is_empty() {
                        vec![color]
                    } else {
                        over(&grounds, &[(color, 1.0)])
                    };
                }
                Surface::Fill(fill) => {
                    for shades in fill.layers() {
                        // What is seen through has the color of what is on the other side of it.
                        let color = |shade: &Shade| match shade.color.as_str() {
                            "transparent" => Some((None, 0.0)),
                            name => Some((Some(design.color(name, is_dark)?), shade.part / 100.0)),
                        };
                        let stops: Option<Vec<_>> = shades.into_iter().map(color).collect();
                        let Some(stops) = stops else { continue };
                        let mut colors = Vec::new();
                        if stops.iter().any(|(color, _)| color.is_none()) {
                            colors.push((Color::BLACK, 0.0));
                        }
                        for (index, (color, part)) in stops.iter().enumerate() {
                            let next = stops.get(index + 1).copied().unwrap_or((*color, *part));
                            let (one, other) = (color.or(next.0), next.0.or(*color));
                            let Some((one, other)) = one.zip(other) else { continue };
                            // Between two colors there are others, and a text can be hard to read on one of those alone.
                            for step in [0.0, 0.25, 0.5, 0.75] {
                                let part = part.mul_add(1.0 - step, next.1 * step);
                                colors.extend(one.with_over(other, step).map(|color| (color, part)));
                            }
                        }
                        if !colors.is_empty() {
                            grounds = over(&grounds, &colors);
                        }
                    }
                }
                Surface::Picture(_, part) => {
                    let ends = [Color::BLACK, Color::WHITE].map(|color| (color, *part));
                    grounds = over(&grounds, &ends);
                }
            }
        }
        grounds
    }

    /// The element whose picture is behind it.
    fn picture(&self) -> Option<BlockId> {
        self.behind.iter().rev().find_map(|surface| match surface {
            Surface::Picture(id, _) => Some(*id),
            _ => None,
        })
    }

    /// What it's on, in words.
    fn in_words(&self) -> &str {
        match self.behind.last() {
            Some(Surface::Color(name)) => name,
            _ => "a gradient",
        }
    }
}

#[derive(Debug, Clone)]
struct Colors {
    text: String,
    /// What is behind it, from the lowest to the one on top.
    behind: Vec<Surface>,
    scheme: Option<String>,
    /// How much of the color of the text comes over what is behind it, when somebody points at it.
    tint: f64,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            text: "color.text".into(),
            behind: vec![Surface::Color("color.page".into())],
            scheme: None,
            tint: 0.0,
        }
    }
}

/// What it looks like on each width: what its named style says, and on top of that what it says itself.
fn looks<'a>(design: &'a Design, element: &'a Element) -> [BTreeMap<&'a str, &'a Json>; 3] {
    let named = element.named().and_then(|name| design.styles().get(name));
    let mut look = BTreeMap::new();
    style::WIDTHS.map(|width| {
        for style in named.map(NamedStyle::style).into_iter().chain([&element.style]) {
            let says = style.get(width).and_then(Json::as_object);
            look.extend(
                says.into_iter()
                    .flat_map(Map::iter)
                    .map(|(name, value)| (name.as_str(), value)),
            );
        }
        look.clone()
    })
}

struct Looking<'a> {
    design: &'a Design,
    all: &'a mut Vec<Advice>,
    sizes: BTreeSet<String>,
    /// The elements with a picture behind a text that somebody has to look at, which is said once for each.
    pictures: BTreeSet<BlockId>,
}

impl Looking<'_> {
    fn at(&mut self, element: &Element, around: &Around) {
        if !element.is_known() {
            // What is in it may look like anything.
            return;
        }
        let looks = looks(self.design, element);
        if looks.iter().all(|look| look.get("hidden") == Some(&&Json::Bool(true))) {
            return;
        }
        let mut here = around.clone();
        let tint = element
            .definition()
            .and_then(|definition| motion::tint(definition, &element.style))
            .and_then(|strength| self.design.strength(&strength));
        for (colors, look) in here.widths.iter_mut().zip(&looks) {
            let text = |name: &str| look.get(name).and_then(|value| value.as_str());
            if element.ty == "core/button" && element.props.get("look").is_none_or(|look| look == "main") {
                colors.text = "color.on-accent".into();
                colors.behind = vec![Surface::Color("color.accent".into())];
            }
            if let Some(scheme) = text("scheme") {
                colors.scheme = Some(scheme.to_owned());
                colors.text = "color.text".into();
                colors.behind = vec![Surface::Color("color.page".into())];
            }
            if let Some(strength) = tint {
                colors.tint = (strength * motion::TINT).min(1.0);
            }
            if let Some(color) = text("color") {
                color.clone_into(&mut colors.text);
            }
            if let Some(behind) = text("background").filter(|behind| *behind != "transparent") {
                colors.behind.push(Surface::Color(behind.to_owned()));
            }
            let fill = |name: &str| text(name).and_then(Fill::read).map(Surface::Fill);
            colors.behind.extend(fill("gradient"));
            let has_picture = ["backPicture", "backVideo"]
                .iter()
                .any(|name| text(name).is_some_and(|picture| picture != style::NOTHING));
            if has_picture {
                let part = look.get("backOpacity").and_then(|part| part.as_f64()).unwrap_or(100.0);
                colors.behind.push(Surface::Picture(element.id, part / 100.0));
            }
            colors.behind.extend(fill("overlay"));
        }
        let says = element.plain().map(str::trim);
        if says == Some("")
            && element.children().next().is_none()
            && element.definition().is_some_and(|one| one.named_by.is_empty())
        {
            let says = format!("the `{}` is empty. Write something in it, or remove it", element.ty);
            self.all.push(advice(element, "empty", says));
        }
        if says.is_some_and(|says| !says.is_empty()) {
            self.sizes.extend(
                looks
                    .iter()
                    .filter_map(|look| look.get("fontSize")?.as_str())
                    .map(str::to_owned),
            );
            self.contrast(element, &looks, &here);
        }
        // A width that is a token is for what is inside a section, and gives way.
        let width = looks[2].get("width").and_then(|value| value.as_str());
        let width = width.filter(|width| !width.starts_with("width.") && self.design.pixels(width) > Some(PHONE));
        if let Some(width) = width {
            let says = format!("`width` is {width} on phones too, which is wider than small ones. Set it for `phone`");
            self.all.push(advice(element, "width", says));
        }
        for child in element.children() {
            self.at(child, &here);
        }
    }

    fn contrast(&mut self, element: &Element, looks: &[BTreeMap<&str, &Json>; 3], here: &Around) {
        let level = element.props.get("level").and_then(Json::as_u64);
        for (colors, look) in here.widths.iter().zip(looks) {
            let size = look.get("fontSize").and_then(|value| value.as_str());
            let size = size.and_then(|size| self.design.pixels(size));
            let is_large = size.map_or(
                element.ty == element::HEADING && level.is_some_and(|level| level < 3),
                |size| size >= LARGE,
            );
            let enough = if is_large { ENOUGH_FOR_LARGE } else { ENOUGH };
            for (scheme, is_dark) in [("light", false), ("dark", true)] {
                if colors.scheme.as_deref().is_some_and(|chosen| chosen != scheme) {
                    continue;
                }
                let Some(text) = self.design.color(&colors.text, is_dark) else {
                    continue;
                };
                let grounds = colors.grounds(self.design, is_dark);
                let least = |tint: f64| {
                    let all = grounds.iter().filter_map(|ground| {
                        let seen = ground.with_over(text, 1.0)?;
                        seen.contrast(ground.under(seen, tint)?)
                    });
                    all.min_by(f64::total_cmp)
                };
                let Some(contrast) = least(0.0) else { continue };
                if let Some(id) = colors.picture().filter(|_| contrast < enough) {
                    if self.pictures.insert(id) {
                        let says = format!(
                            "nobody can tell from here whether this can be read: there's a picture behind it. In {scheme} it can be as \
                             little as {:.1}, and it should be {enough} or more. Look at it, or put a color on top of the picture with \
                             `overlay`, such as `#000000/60%`",
                            (contrast * 10.0).floor() / 10.0,
                        );
                        self.all.push(advice(element, "contrast", says));
                    }
                    return;
                }
                let pointed_at = least(colors.tint);
                if contrast >= enough
                    && let Some(contrast) = pointed_at.filter(|contrast| *contrast < enough)
                {
                    let says = format!(
                        "when somebody points at it, the text is harder to read. In {scheme} that is a contrast of {:.1}, and it \
                         should be {enough} or more. Choose a lower `strength`, or `hover: lift`",
                        (contrast * 10.0).floor() / 10.0,
                    );
                    self.all.push(advice(element, "contrast", says));
                    return;
                }
                if contrast < enough {
                    let says = format!(
                        "the text is {} on {}. In {scheme} that is a contrast of {:.1}{}, and it should be {enough} or more",
                        colors.text,
                        colors.in_words(),
                        // Never rounded up to what would be enough.
                        (contrast * 10.0).floor() / 10.0,
                        if colors.in_words() == "a gradient" {
                            " in places"
                        } else {
                            ""
                        },
                    );
                    self.all.push(advice(element, "contrast", says));
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::design::Design;
    use crate::page::tests::Dice;
    use crate::page::{Elements, Page, ready_sections};

    fn page(text: &str) -> Page {
        Page::from_new_text(text, &Elements::built_in(), &Dice::new(1)).unwrap_or_else(|error| panic!("{error}"))
    }

    fn about(text: &str) -> Vec<&'static str> {
        page(text)
            .advice(&Design::default())
            .iter()
            .map(|one| one.about)
            .collect()
    }

    #[test]
    fn our_own_sections_have_nothing_to_say_about() {
        for language in ["en", "nb"] {
            for one in ready_sections(language, language).as_array().unwrap() {
                let advice = page(one["text"].as_str().unwrap()).advice(&Design::default());
                // One that isn't the first has a heading of the second level, below the title of the entry.
                assert_eq!(advice, [], "{language} {}", one["name"]);
            }
        }
    }

    #[test]
    fn what_could_be_better_is_said_where_it_is() {
        for (text, says) in [
            (
                r#"<heading level="1">Bread</heading><heading level="2">Rye</heading>"#,
                &[][..],
            ),
            (
                r#"<heading level="1">Bread</heading><heading level="4">Rye</heading>"#,
                &["headings"],
            ),
            (r#"<heading level="3">Rye</heading>"#, &["headings"]),
            (
                r#"<heading level="1">Bread</heading><heading level="1">Rye</heading>"#,
                &["title"],
            ),
            ("<paragraph></paragraph>", &["empty"]),
            (r#"<button link="/order"></button>"#, &["name"]),
            (
                r#"<paragraph style="color: color.surface">Hi</paragraph>"#,
                &["contrast"],
            ),
            (
                r#"<paragraph style="color: color.surface" style.phone="color: color.text">Hi</paragraph>"#,
                &["contrast"],
            ),
            (
                r#"<section style="background: color.accent"><paragraph>Hi</paragraph></section>"#,
                &["contrast"],
            ),
            (
                r#"<section style="background: color.accent"><paragraph style="color: color.on-accent">Hi</paragraph></section>"#,
                &[],
            ),
            (
                r#"<section style="scheme: dark"><paragraph>Hi</paragraph></section>"#,
                &[],
            ),
            (
                r#"<section style="background: color.surface"><button link="/a">Go</button></section>"#,
                &[],
            ),
            (
                r#"<container style="width: 700px"><paragraph>Hi</paragraph></container>"#,
                &["width"],
            ),
            (
                r#"<container style="width: 700px" style.phone="width: 280px"><paragraph>Hi</paragraph></container>"#,
                &[],
            ),
            (
                r#"<paragraph css="animation: up 2s infinite; @keyframes up { to { rotate: 9deg; } }">Hi</paragraph>"#,
                &["motion"],
            ),
            (
                r#"<paragraph css="@media (prefers-reduced-motion: no-preference) { animation: up 2s; } @keyframes up { to { rotate: 9deg; } }">Hi</paragraph>"#,
                &[],
            ),
        ] {
            assert_eq!(about(text), says, "{text}");
        }
        let sizes: String = ["xs", "s", "m", "l", "xl", "2xl"]
            .iter()
            .map(|size| format!("<paragraph style=\"fontSize: size.{size}\">Hi</paragraph>"))
            .collect();
        assert_eq!(about(&sizes), ["sizes"]);
    }

    /// What a gradient or a picture does to the text on it, as far as anybody can know that here.
    #[test]
    fn what_is_behind_a_text_counts_with_all_of_its_layers() {
        let on = |style: &str, text: &str| {
            let text = format!(
                r#"<section style="{style}"><paragraph style="color: {text}">Hi</paragraph><paragraph style="color: {text}">Ho</paragraph></section>"#
            );
            page(&text).advice(&Design::default())
        };
        let picture = "backPicture: 018f0000-0000-7000-8000-000000000001";
        for (style, text, is_right) in [
            ("gradient: linear(120deg, #0a0118, #1f0a38)", "#ffffff", true),
            ("gradient: linear(120deg, #0a0118, #f0f0f0)", "#ffffff", false),
            // Each end is far from the text, and the middle isn't.
            ("gradient: linear(#000000, #ffffff)", "#777777", false),
            // A soft glow on a dark color hardly changes it, and a strong one does.
            (
                "background: #0a0118; gradient: radial(#a040ff/20%, transparent)",
                "#ffffff",
                true,
            ),
            (
                "background: #0a0118; gradient: radial(#ffe0f0/90%, transparent)",
                "#ffffff",
                false,
            ),
            ("background: #ffffff; gradient: #000000/90%", "#ffffff", true),
            // The one on top hides what is under it.
            ("gradient: #101010, linear(#ffffff, #eeeeee)", "#ffffff", true),
        ] {
            assert_eq!(on(style, text).is_empty(), is_right, "{style}");
        }
        assert_eq!(
            on("gradient: linear(#ffffff, #eeeeee)", "#ffffff")[0].says,
            "the text is #ffffff on a gradient. In light that is a contrast of 1.0 in places, and it should be 4.5 or more"
        );
        // Of a picture nobody knows. That is said once, and not at all when what is on top of it is enough for any picture.
        let unknown = on(picture, "#ffffff");
        assert_eq!(unknown.len(), 1);
        assert!(unknown[0].says.starts_with("nobody can tell"), "{}", unknown[0].says);
        assert_eq!(on(&format!("{picture}; overlay: #000000/80%"), "#ffffff"), []);
        assert_eq!(
            on(&format!("background: #000000; {picture}; backOpacity: 20"), "#ffffff"),
            []
        );
        assert_eq!(on(&format!("{picture}; overlay: #000000/20%"), "#ffffff").len(), 1);
    }

    #[test]
    fn the_design_of_the_site_decides() {
        let pale = Design::from_json(&json!({ "color": { "accent": { "light": "#ffcc00", "dark": "#ffcc00" } } }));
        let advice = page(r#"<button link="/order">Order</button>"#).advice(&pale.unwrap());
        assert_eq!(advice.len(), 1);
        let json: Json = advice[0].to_json();
        assert_eq!(
            json["says"],
            "the text is color.on-accent on color.accent. In light that is a contrast of 1.5, and it should be 4.5 or more"
        );
    }
}
