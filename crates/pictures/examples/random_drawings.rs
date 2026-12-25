//! Makes random drawings out of everything that a drawing can have, and keeps the copies of those that stay drawings:
//!
//! ```sh
//! cargo run --release -p componentor-pictures --example random_drawings -- <folder> <first seed> <how many>
//! ```
//!
//! For each it writes a line with its number, what part it is of what a drawing may be, and its size. Browsers are timed
//! with the copies in `crates/server/tests/browser/drawings.spec.js`: one that is little to us and slow to them is a mistake
//! in what we count.
//!
//! **Every other one is made of what is allowed, right at the limit:** one to three features, each as often as fits.
//!
//! **The rest knows nothing of what is allowed or was wrong before.** It draws every value from the same few lists, right
//! ones, wrong ones and extreme ones. What makes it find something is that it repeats itself: whatever it chooses once, it
//! can choose thousands of times, in a row or inside each other. And when a drawing is refused because it's too much, it
//! makes the same one with fewer parts, until it's as much as we allow.

use std::fmt::Write as _;
use std::path::Path;

use componentor_pictures::{Found, Limits, Refused, make};

/// How much smaller the same drawing gets each time that it's too much.
const SMALLER: f64 = 0.6;
/// So small, that there's nothing left to find in it.
const SMALLEST: f64 = 0.0005;
/// No drawing is written longer than this.
const LONGEST: usize = 1_500_000;
/// How often one at the limit is tried, to get close to it.
const STEPS: u32 = 12;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, first, count] = &arguments[..] else {
        eprintln!("Give a folder, the first seed, and how many.");
        std::process::exit(2);
    };
    let (first, count): (u64, u64) = (first.parse().unwrap(), count.parse().unwrap());
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder).unwrap();
    let next = std::sync::atomic::AtomicU64::new(first);
    std::thread::scope(|scope| {
        let threads = std::env::var("THREADS")
            .ok()
            .and_then(|threads| threads.parse().ok())
            .unwrap_or(4);
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= first + count {
                        break;
                    }
                    one(folder, seed);
                }
            });
        }
    });
}

fn one(folder: &Path, seed: u64) {
    let mut size = 1.0;
    let is_at_the_limit = seed.is_multiple_of(2);
    // The largest that was accepted, and the smallest that wasn't.
    let mut between = (0.0, 1.0);
    let mut kept = None;
    for _ in 0..STEPS {
        if !is_at_the_limit {
            break;
        }
        let drawing = Drawing::new(seed, size).at_the_limit();
        if let Ok(made) = make(drawing.as_bytes(), &Limits::default()) {
            between.0 = size;
            kept = Some(made);
        } else {
            between.1 = size;
        }
        size = f64::midpoint(between.0, between.1);
    }
    if let Some(made) = kept {
        keep(folder, seed, &made.copies[0].bytes, between.0);
    }
    while !is_at_the_limit && size > SMALLEST {
        let drawing = Drawing::new(seed, size).whole();
        match make(drawing.as_bytes(), &Limits::default()) {
            Ok(made) => {
                keep(folder, seed, &made.copies[0].bytes, size);
                return;
            }
            Err(Refused::Suspicious(found))
                if found
                    .iter()
                    .all(|one| matches!(one.found, Found::TooMuch | Found::TooDeep)) => {}
            Err(_) => return,
        }
        size *= SMALLER;
    }
}

fn keep(folder: &Path, seed: u64, copy: &[u8], size: f64) {
    std::fs::write(folder.join(format!("{seed}.svg")), copy).unwrap();
    let cost = componentor_pictures::svg::cost(std::str::from_utf8(copy).unwrap()).unwrap();
    println!("{seed} {:.3} {size:.4}", cost.share());
}

/// A few numbers that lead to many others (SplitMix64).
#[derive(Clone, Copy)]
struct Random(u64);

impl Random {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut number = self.0;
        number = (number ^ (number >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        number = (number ^ (number >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        number ^ (number >> 31)
    }

    /// From 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn chance(&mut self, part: f64) -> bool {
        self.part() < part
    }

    #[allow(clippy::cast_possible_truncation)]
    fn one<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[(self.next() % from.len() as u64) as usize]
    }
}

/// Parts that others refer to, and how many there are of each kind.
const OTHERS: &[&str] = &["clipPath", "linearGradient", "radialGradient", "symbol", "g"];
const EACH: u64 = 2;

struct Drawing {
    /// What is chosen. It's set back to repeat a choice.
    choose: Random,
    /// The numbers in it, which go on, so that no two are the same.
    vary: Random,
    /// How many there are of everything that there can be many of.
    size: f64,
    text: String,
    depth: u32,
}

impl Drawing {
    const fn new(seed: u64, size: f64) -> Self {
        Self {
            choose: Random(seed.wrapping_mul(0x1234_5678_9abc_def1)),
            vary: Random(seed),
            size,
            text: String::new(),
            depth: 0,
        }
    }

    /// Between 1 and `most`, each length as likely as ten times that length.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn many(&mut self, most: f64) -> usize {
        let count = most.powf(self.choose.part()) * self.size;
        count.max(1.0) as usize
    }

    /// Do the same thing so many times: the choices are the same each time, and the numbers aren't.
    fn again(&mut self, times: usize, mut thing: impl FnMut(&mut Self)) {
        let start = self.choose;
        for _ in 0..times {
            if self.text.len() > LONGEST {
                break;
            }
            self.choose = start;
            thing(self);
        }
    }

    fn whole(mut self) -> String {
        self.text
            .push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 900 900\">");
        if self.choose.chance(0.3) {
            self.text.push_str("<style>");
            for class in 0..3 {
                let _ = write!(self.text, ".c{class}{{");
                self.styles();
                self.text.push('}');
            }
            self.text.push_str("</style>");
        }
        for kind in OTHERS {
            for number in 0..EACH {
                if self.choose.chance(0.5) {
                    self.other(kind, number);
                }
            }
        }
        let parts = 1 + self.choose.next() % 3;
        for _ in 0..parts {
            self.part();
        }
        self.text.push_str("</svg>");
        self.text
    }

    /// A number of any size, and sometimes one that makes no sense.
    fn number(&mut self) -> String {
        let usual = [
            "0", ".001", ".02", ".3", "1", "3", "10", "40", "100", "300", "900", "5000", "100000", "1000000",
        ];
        let number = match self.choose.next() % 40 {
            0 => return "-5".to_owned(),
            1 => return "1e3".to_owned(),
            2 => return "nan".to_owned(),
            _ => self.choose.one(&usual),
        };
        if self.choose.chance(0.5) {
            return number.to_owned();
        }
        let number: f64 = number.parse().unwrap();
        format!("{:.3}", number * (0.5 + self.vary.part()))
    }

    fn length(&mut self) -> String {
        let unit = if self.choose.chance(0.8) {
            ""
        } else {
            self.choose.one(&["px", "em", "%", "mm", "pt", "vw", "x"])
        };
        self.number() + unit
    }

    /// Somewhere in the drawing.
    fn place(&mut self) -> String {
        format!("{:.2}", self.vary.part() * 900.0)
    }

    fn reference(&mut self, kinds: &[&'static str]) -> String {
        let (kind, number) = (self.choose.one(kinds), self.choose.next() % EACH);
        format!("url(#{kind}{number})")
    }

    fn color(&mut self) -> &'static str {
        self.choose.one(&[
            "red",
            "#00f8",
            "none",
            "rgb(1,2,3)",
            "rgba(9,99,9,.5)",
            "hsl(9 50% 50%)",
            "currentColor",
            "transparent",
            "inherit",
            "#12345",
            "rgb(1)",
            "context-fill",
            "context-stroke",
            "nothing",
        ])
    }

    /// Something about how a part looks, and what it's called.
    fn look(&mut self) -> (&'static str, String) {
        let name = self.choose.one(&[
            "fill",
            "fill",
            "stroke",
            "stroke",
            "stroke",
            "stroke-width",
            "stroke-width",
            "stroke-dasharray",
            "stroke-dasharray",
            "stroke-linejoin",
            "stroke-linecap",
            "stroke-miterlimit",
            "opacity",
            "fill-opacity",
            "stroke-opacity",
            "clip-path",
            "transform",
            "transform",
            "vector-effect",
            "fill-rule",
            "display",
            "visibility",
            "overflow",
            "color",
            "paint-order",
            "shape-rendering",
            "stroke-dashoffset",
            "width",
            "r",
        ]);
        let value = match name {
            "fill" | "stroke" if self.choose.chance(0.3) => self.reference(&["linearGradient", "radialGradient", "g"]),
            "fill" | "stroke" | "color" => self.color().to_owned(),
            "stroke-width" | "stroke-dashoffset" | "width" | "r" => self.length(),
            "stroke-dasharray" => {
                let count = 1 + self.choose.next() % 3;
                let lengths: Vec<_> = (0..count).map(|_| self.length()).collect();
                lengths.join(self.choose.one(&[" ", ",", ", ", ",,"]))
            }
            "stroke-linejoin" => self.choose.one(&["round", "bevel", "miter", "arcs"]).to_owned(),
            "stroke-linecap" => self.choose.one(&["round", "square", "butt"]).to_owned(),
            "stroke-miterlimit" => self.number(),
            "opacity" | "fill-opacity" | "stroke-opacity" => self.choose.one(&[".5", "50%", "1", "0", "2"]).to_owned(),
            "clip-path" => self.reference(&["clipPath"]),
            "transform" => {
                let number = self.number();
                match self.choose.next() % 6 {
                    0 => format!("scale({number})"),
                    1 => format!("translate({number} {number})"),
                    2 => format!("rotate({number})"),
                    3 => format!("skewX({number})"),
                    4 => "scale(1.1)".to_owned(),
                    _ => "matrix(.9 .1 -.1 .9 3 3)".to_owned(),
                }
            }
            "vector-effect" => "non-scaling-stroke".to_owned(),
            "fill-rule" => "evenodd".to_owned(),
            "display" => self.choose.one(&["none", "inline"]).to_owned(),
            "visibility" => self.choose.one(&["hidden", "visible"]).to_owned(),
            "overflow" => self.choose.one(&["hidden", "visible"]).to_owned(),
            "paint-order" => "stroke".to_owned(),
            "shape-rendering" => self.choose.one(&["crispEdges", "geometricPrecision"]).to_owned(),
            _ => unreachable!("{name}"),
        };
        (name, value)
    }

    fn styles(&mut self) {
        let count = 1 + self.choose.next() % 3;
        for _ in 0..count {
            let (name, value) = self.look();
            let _ = write!(self.text, "{name}:{value};");
        }
    }

    fn looks(&mut self) {
        match self.choose.next() % 6 {
            0 => {}
            1 => {
                let text = format!(" class=\"c{}\"", self.choose.next() % 3);
                self.text.push_str(&text);
            }
            2 => {
                self.text.push_str(" style=\"");
                self.styles();
                self.text.push('"');
            }
            _ => {
                let mut names = Vec::new();
                for _ in 0..1 + self.choose.next() % 4 {
                    let (name, value) = self.look();
                    if !names.contains(&name) {
                        let _ = write!(self.text, " {name}=\"{value}\"");
                        names.push(name);
                    }
                }
            }
        }
    }

    /// The lines of a path: a few rows, each of the same steps again and again.
    fn line(&mut self) {
        self.text.push_str("M0 0");
        for _ in 0..1 + self.choose.next() % 3 {
            let (count, how) = (self.many(60_000.0), self.choose.next() % 4);
            let letter = self.choose.one(&[
                "L", "l", "H", "v", "Q", "q", "T", "t", "C", "c", "S", "s", "A", "a", "M", "Z",
            ]);
            #[allow(clippy::cast_precision_loss)]
            let step = 900.0 / count as f64;
            let mut at = 0.0;
            self.again(count, |own| {
                at += step;
                let mut coordinate = || {
                    let part = own.vary.part();
                    match how {
                        // All over the place, along a line, along a line with ups and downs, and around where it is.
                        0 => part * 900.0,
                        1 => at,
                        2 => at + part * 9.0,
                        _ => part * 2.0 - 1.0,
                    }
                };
                let values: Vec<f64> = match letter.to_ascii_uppercase().as_str() {
                    "Z" => vec![],
                    "H" | "V" => vec![coordinate()],
                    "L" | "T" | "M" => (0..2).map(|_| coordinate()).collect(),
                    "S" | "Q" => (0..4).map(|_| coordinate()).collect(),
                    "C" => (0..6).map(|_| coordinate()).collect(),
                    _ => vec![coordinate(), 40.0, 0.0, 1.0, 0.0, coordinate(), coordinate()],
                };
                own.text.push_str(letter);
                for value in values {
                    let _ = write!(own.text, "{value:.2} ");
                }
            });
        }
    }

    /// Something that is drawn, once or many times, alone or deep inside others.
    fn part(&mut self) {
        if self.depth > 3 || self.text.len() > LONGEST {
            return;
        }
        self.depth += 1;
        let around = if self.choose.chance(0.5) { self.many(40.0) } else { 0 };
        let start = self.choose;
        self.again(around, |own| {
            own.text.push_str("<g");
            own.looks();
            own.text.push('>');
        });
        if around == 0 {
            self.choose = start;
        }
        let times = if self.choose.chance(0.6) {
            self.many(20_000.0)
        } else {
            1
        };
        self.again(times, Self::element);
        self.text.push_str(&"</g>".repeat(around));
        self.depth -= 1;
    }

    fn element(&mut self) {
        match self.choose.next() % 12 {
            0..=2 => {
                self.text.push_str("<path d=\"");
                self.line();
                self.text.push('"');
                self.looks();
                self.text.push_str("/>");
            }
            3 => {
                self.text.push_str("<polygon points=\"");
                let count = self.many(20_000.0);
                self.again(count, |own| {
                    let text = format!("{} {} ", own.place(), own.place());
                    own.text.push_str(&text);
                });
                self.text.push('"');
                self.looks();
                self.text.push_str("/>");
            }
            4 => {
                let text = format!("<rect x=\"{}\" y=\"{}\"", self.place(), self.place());
                self.text.push_str(&text);
                let text = format!(" width=\"{}\" height=\"{}\"", self.length(), self.length());
                self.text.push_str(&text);
                self.looks();
                self.text.push_str("/>");
            }
            5 => {
                let text = format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"",
                    self.place(),
                    self.place(),
                    self.length()
                );
                self.text.push_str(&text);
                self.looks();
                self.text.push_str("/>");
            }
            6 => {
                let text = format!("<line x1=\"{}\" y1=\"{}\"", self.place(), self.place());
                self.text.push_str(&text);
                let text = format!(" x2=\"{}\" y2=\"{}\"", self.place(), self.length());
                self.text.push_str(&text);
                self.looks();
                self.text.push_str("/>");
            }
            7..=9 => {
                let text = format!(
                    "<use href=\"#{}{}\"",
                    self.choose.one(&["symbol", "g"]),
                    self.choose.next() % EACH
                );
                self.text.push_str(&text);
                self.looks();
                self.text.push_str("/>");
            }
            10 => {
                self.text.push_str("<svg viewBox=\"0 0 9 9\"");
                self.looks();
                self.text.push('>');
                self.part();
                self.text.push_str("</svg>");
            }
            _ => {
                self.text.push_str("<g");
                self.looks();
                self.text.push('>');
                self.part();
                self.text.push_str("</g>");
            }
        }
    }

    /// A part that others refer to.
    fn other(&mut self, kind: &'static str, number: u64) {
        let _ = write!(self.text, "<{kind} id=\"{kind}{number}\"");
        let units = ["", "userSpaceOnUse", "objectBoundingBox"];
        let unit = |own: &mut Self, name: &str| {
            let unit = own.choose.one(&units);
            if !unit.is_empty() {
                let _ = write!(own.text, " {name}=\"{unit}\"");
            }
        };
        match kind {
            "clipPath" => unit(self, "clipPathUnits"),
            "linearGradient" | "radialGradient" => unit(self, "gradientUnits"),
            "symbol" => self.text.push_str(" viewBox=\"0 0 900 900\""),
            _ => {}
        }
        self.looks();
        self.text.push('>');
        match kind {
            "linearGradient" | "radialGradient" => {
                let stops = self.many(200.0);
                self.again(stops, |own| {
                    let text = format!("<stop offset=\"{:.3}\" stop-color=\"red\"/>", own.vary.part());
                    own.text.push_str(&text);
                });
            }
            _ => self.part(),
        }
        let _ = write!(self.text, "</{kind}>");
    }

    /// One to three things that a drawing may have, each many times.
    fn at_the_limit(mut self) -> String {
        self.text
            .push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 900 900\">");
        for name in 0..1 + self.choose.next() % 3 {
            self.feature(name);
        }
        self.text.push_str("</svg>");
        self.text
    }

    /// How a shape is painted, so that a browser can't do it in a shorter way.
    fn paint(&mut self) -> String {
        let plain = self.choose.one(&[
            "fill=\"red\"",
            "fill=\"red\" fill-opacity=\".3\"",
            "fill=\"none\" stroke=\"red\"",
            "fill=\"none\" stroke=\"red\" stroke-width=\"9\" stroke-linejoin=\"round\" stroke-linecap=\"round\"",
            "fill=\"#0f08\" stroke=\"#f008\" stroke-width=\"40\" stroke-linejoin=\"round\"",
            "fill=\"none\" stroke=\"red\" stroke-width=\"200\" stroke-opacity=\".5\"",
            "fill=\"none\" stroke=\"red\" stroke-width=\"3\" vector-effect=\"non-scaling-stroke\"",
            "fill-rule=\"evenodd\" fill=\"red\" transform=\"skewX(20) rotate(9)\"",
        ]);
        plain.to_owned()
    }

    /// `name` keeps the parts apart that it refers to.
    fn feature(&mut self, name: u64) {
        let which = self.choose.next() % 13;
        // Each length is as likely as ten times that length.
        let long = 9.0 * 100_f64.powf(self.choose.part());
        let colors = 2 + self.choose.next() % 63;
        let kind = self.choose.one(&["linearGradient", "radialGradient"]);
        let spread = self.choose.one(&["pad", "reflect", "repeat"]);
        let whole = "<rect width=\"900\" height=\"900\"";
        match which {
            // Many small parts, one by one or shown again.
            0 => {
                let paint = self.paint();
                let _ = write!(
                    self.text,
                    "<defs><path id=\"s{name}\" d=\"M0 0h{long:.0}v{long:.0}z\" {paint}/></defs>"
                );
                self.times(10_000.0, |own| {
                    let (x, y) = (own.place(), own.place());
                    let _ = write!(own.text, "<use href=\"#s{name}\" x=\"{x}\" y=\"{y}\"/>");
                });
            }
            // One shape with many points, near each other or far apart.
            1..=3 => {
                let (letter, points) = (
                    self.choose.one(&["l", "c", "q", "a"]),
                    self.choose.one(&["one", "few", "many"]),
                );
                let (lines, paint) = (if points == "one" { 1.0 } else { 40.0 }, self.paint());
                for _ in 0..if points == "many" { 40 } else { 1 } {
                    let (x, y) = (self.place(), self.place());
                    let _ = write!(self.text, "<path {paint} d=\"M{x} {y}");
                    self.times(200_000.0 / lines, |own| {
                        let mut step = || (own.vary.part() - 0.5) * long;
                        let _ = match letter {
                            "l" => write!(own.text, "l{:.1} {:.1}", step(), step()),
                            "q" => write!(own.text, "q{:.1} {:.1} {:.1} {:.1}", step(), step(), step(), step()),
                            "a" => write!(
                                own.text,
                                "a{long:.1} {:.1} 0 1 0 {:.1} {:.1}",
                                long / 3.0,
                                step(),
                                step()
                            ),
                            _ => write!(
                                own.text,
                                "c{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                                step(),
                                step(),
                                step(),
                                step(),
                                step(),
                                step()
                            ),
                        };
                    });
                    self.text.push_str("\"/>");
                }
            }
            // The whole drawing painted over, with plain colors or with gradients.
            4 => {
                self.times(100.0, |own| {
                    let color = own.vary.next() % 0xfff;
                    let _ = write!(
                        own.text,
                        "<circle cx=\"450\" cy=\"450\" r=\"640\" fill=\"#{color:03x}8\"/>"
                    );
                });
            }
            5 | 6 => {
                let mut at = 0;
                self.times(if which == 5 { 40.0 } else { 1_000.0 }, |own| {
                    let _ = write!(
                        own.text,
                        "<{kind} id=\"g{name}x{at}\" spreadMethod=\"{spread}\" gradientTransform=\"scale(.2) rotate(9)\">"
                    );
                    for stop in 0..colors {
                        let color = own.vary.next() % 0xfff;
                        #[allow(clippy::cast_precision_loss)]
                        let offset = stop as f64 / colors as f64;
                        let _ = write!(own.text, "<stop offset=\"{offset:.3}\" stop-color=\"#{color:03x}c\"/>");
                    }
                    let _ = write!(own.text, "</{kind}>");
                    let (x, size) = if which == 5 {
                        ("0".to_owned(), 900.0)
                    } else {
                        (own.place(), long)
                    };
                    let _ = write!(
                        own.text,
                        "<rect x=\"{x}\" width=\"{size:.0}\" height=\"{size:.0}\" fill=\"url(#g{name}x{at})\"/>"
                    );
                    at += 1;
                });
            }
            // See-through sheets, next to each other and laid over each other.
            7 => {
                let deep = 1 + usize::try_from(self.choose.next() % 8).unwrap();
                self.times(20.0, |own| {
                    own.text
                        .push_str(&format!("<g opacity=\".9\">{whole} fill=\"#00f3\"/>").repeat(deep));
                    own.text.push_str(&"</g>".repeat(deep));
                });
            }
            // Cut out with round shapes, and with many points.
            8 => {
                let _ = write!(
                    self.text,
                    "<clipPath id=\"c{name}\"><circle cx=\"450\" cy=\"450\" r=\"449\"/>"
                );
                self.times(1_000.0, |own| {
                    let (x, y) = (own.place(), own.place());
                    let _ = write!(own.text, "<circle cx=\"{x}\" cy=\"{y}\" r=\"{long:.0}\"/>");
                });
                self.text.push_str("</clipPath>");
                self.times(20.0, |own| {
                    let _ = write!(own.text, "<g clip-path=\"url(#c{name})\">{whole}/></g>");
                });
            }
            // Dots, small ones and some as wide as the drawing.
            9 => {
                let ends = self.choose.one(&["round", "square"]);
                let _ = write!(
                    self.text,
                    "<path fill=\"none\" stroke=\"red\" stroke-width=\"{long:.1}\" stroke-linecap=\"{ends}\" d=\""
                );
                self.times(60_000.0, |own| {
                    let (x, y) = (own.place(), own.place());
                    let _ = write!(own.text, "M{x} {y}z");
                });
                self.text.push_str("\"/>");
            }
            // One line with very many dashes, as wide as it can be.
            10 => {
                let _ = write!(
                    self.text,
                    "<path fill=\"none\" stroke=\"red\" stroke-width=\"{long:.1}\" d=\"M0 450C300 440 600 460 900 450\" \
                     stroke-dasharray=\"{0:.4} {0:.4}\"/>",
                    0.05 / self.size
                );
            }
            // Parts that are cut off at their sides, turned, inside each other and next to each other.
            11 => {
                let deep = 1 + usize::try_from(self.choose.next() % 8).unwrap();
                self.times(5_000.0, |own| {
                    let (x, y) = (own.place(), own.place());
                    let _ = write!(own.text, "<g transform=\"translate({x} {y})\">");
                    let one = format!("<g transform=\"rotate(9)\"><svg width=\"{long:.0}\" height=\"{long:.0}\">");
                    own.text.push_str(&one.repeat(deep));
                    own.text.push_str(whole);
                    own.text.push_str(" fill=\"#00f3\"/>");
                    own.text.push_str(&"</svg></g>".repeat(deep));
                    own.text.push_str("</g>");
                });
            }
            // Dashes.
            _ => {
                let _ = write!(
                    self.text,
                    "<g fill=\"none\" stroke=\"red\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-dasharray=\"{:.2} 1\">",
                    long / 3.0,
                    long / 9.0
                );
                self.times(2_000.0, |own| {
                    let text = [(); 7].map(|()| own.place());
                    let [y, a, b, c, d, x, z] = &text;
                    let _ = write!(own.text, "<path d=\"M0 {y}C{a} {b} {c} {d} {x} {z}\"/>");
                });
                self.text.push_str("</g>");
            }
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // It's a count.
    fn times(&mut self, most: f64, mut thing: impl FnMut(&mut Self)) {
        for _ in 0..(most * self.size).max(1.0) as usize {
            if self.text.len() < LONGEST {
                thing(self);
            }
        }
    }
}
