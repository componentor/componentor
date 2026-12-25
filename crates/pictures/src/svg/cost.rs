//! Which drawings stay drawings: those that browsers draw in a time that we can tell.
//!
//! **Only what costs as much as it looks.** Shapes and lines, plain colors, gradients, groups, copies of parts, see-through
//! parts and simple cut-outs take a browser as long as they have points and cover pixels. That is all that a drawing may
//! have. Text, effects, masks, patterns, arrowheads, pictures and blends are different: a few letters of code can ask for
//! any amount of work, and each browser does it in another way. A drawing with one of those isn't lost. The browser of
//! the person who uploads it makes it into a sharp picture.
//!
//! **What is left is added up,** in the copy, the way a browser goes through it: each part that is shown again counts
//! again. There are a few sums ([`Cost`]), and each has a limit ([`MOST`]), which was measured in Chromium, Firefox
//! and WebKit for a drawing that is 2,600 pixels wide on a screen with double density, which is 27 million pixels. The random
//! test in `tests/browser/drawings.spec.js` makes drawings right at the limits and shows them in all three.
//!
//! It's a list of what may be there. Whatever isn't on it, such as something that a later version writes, makes the
//! drawing a picture.

use std::collections::HashMap;

use roxmltree::{Document, Node, NodeId};

use super::path::Outline;
use super::work::Work;
use super::{number, stopped, transform};
use crate::format::Format;
use crate::refused::{Finding, Found, Refused};

/// How much there is to draw.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cost {
    /// Parts, each as often as it's shown.
    pub parts: f64,
    /// Points of shapes and lines, and dashes.
    pub points: f64,
    /// How long all edges are together, in widths of the drawing. Browsers go down every edge row by row.
    pub edges: f64,
    /// How many edges cross the same row, squared, for each shape. Browsers sort them there.
    pub crossings: f64,
    /// How often the whole drawing is painted over. A gradient counts [`GRADIENT`] or [`REPEATED`] times, and a see-through or cut out
    /// part [`SHEET`] times more.
    pub painted: f64,
    /// Colors of gradients, each time that one is used.
    pub stops: f64,
}

/// The most of each, when there is nothing of the others: together they can be one whole. The slowest browser needs two
/// to three seconds for that on an ordinary laptop.
pub const MOST: Cost = Cost {
    parts: 40_000.0,
    points: 200_000.0,
    edges: 5_000.0,
    crossings: 400_000.0,
    painted: 50.0,
    stops: 2_000.0,
};

impl Cost {
    /// What part it is of what a drawing may be. More than 1 is too much.
    pub fn share(&self) -> f64 {
        self.parts / MOST.parts
            + self.points / MOST.points
            + self.edges / MOST.edges
            + self.crossings / MOST.crossings
            + self.painted / MOST.painted
            + self.stops / MOST.stops
    }
}

/// The most colors of one gradient.
const MOST_STOPS: usize = 64;
/// The most points of what something is cut out with.
const MOST_CUT: f64 = 5_000.0;
const GRADIENT: f64 = 4.0;
/// One that starts again and again.
const REPEATED: f64 = 20.0;
const SHEET: f64 = 4.0;
const DASH: f64 = 4.0;
/// How many sheets can be laid over each other. Each takes the memory of the whole drawing.
const MOST_SHEETS: usize = 8;
/// How many pixels wide a drawing is at least, for lines that are as wide wherever it's shown.
const SMALLEST_SHOWN: f64 = 100.0;
/// How many parts are inside or show each other in a row. Real drawings have a handful.
const DEEPEST: usize = 60;

const ELEMENTS: &[&str] = &[
    "circle",
    "clipPath",
    "defs",
    "ellipse",
    "g",
    "line",
    "linearGradient",
    "path",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "svg",
    "switch",
    "symbol",
    "use",
];

/// Attributes that a drawing can't have, unless they say that there is nothing.
const NEVER: &[&str] = &["filter", "marker-end", "marker-mid", "marker-start", "mask"];

/// What a part gets from around it.
#[derive(Debug, Clone, Copy)]
struct Around<'a> {
    fill: Option<Node<'a, 'a>>,
    has_fill: bool,
    stroke: Option<Node<'a, 'a>>,
    has_stroke: bool,
    width: f64,
    miter: f64,
    dashes: Option<f64>,
    /// Whether a line goes on a little where it ends, so that one without a length is a dot.
    has_ends: bool,
    /// Whether straight sides can stand askew here.
    is_turned: bool,
    /// Whether lines are as wide on the screen as they say, however large the drawing is shown.
    is_fixed: bool,
    /// How many sheets are laid over each other here.
    sheets: usize,
    /// How many widths of the drawing one of its numbers is at most.
    zoom: f64,
    /// The longer side of what is seen, which `100%` is.
    space: f64,
}

struct Sum<'a, 'w> {
    ids: HashMap<&'a str, Node<'a, 'a>>,
    work: &'w mut Work,
    all: Cost,
    /// The most that its share can be.
    most: f64,
    open: Vec<NodeId>,
}

enum Wrong {
    Found(Found),
    Stop(super::Stop),
}

impl From<super::Stop> for Wrong {
    fn from(stop: super::Stop) -> Self {
        Self::Stop(stop)
    }
}

const TOO_MUCH: Wrong = Wrong::Found(Found::TooMuch);

/// Whether a copy can stay a drawing.
pub fn check(copy: &str, work: &mut Work) -> Result<(), Refused> {
    let document = Document::parse(copy).map_err(|_| Refused::Damaged(Format::Svg))?;
    match add_up(&document, work, 1.0) {
        Ok(_) => Ok(()),
        Err(Wrong::Found(found)) => Err(Refused::Suspicious(vec![Finding { found, line: None }])),
        Err(Wrong::Stop(stop)) => Err(stopped(stop)),
    }
}

/// How much a copy is to draw, however much that is. `None` when it has something that a drawing can't have.
pub fn of(copy: &str) -> Option<Cost> {
    let document = Document::parse(copy).ok()?;
    let clock = crate::clock::Clock::new(std::time::Duration::MAX);
    add_up(&document, &mut Work::new(clock), f64::MAX).ok()
}

fn add_up(document: &Document, work: &mut Work, most: f64) -> Result<Cost, Wrong> {
    for node in document.descendants().filter(Node::is_element) {
        work.spend(1)?;
        if !is_allowed(node) {
            return Err(TOO_MUCH);
        }
    }
    let mut sum = Sum {
        ids: document
            .descendants()
            .filter_map(|node| Some((node.attribute("id")?, node)))
            .collect(),
        work,
        all: Cost::default(),
        most,
        open: Vec::new(),
    };
    let around = Around {
        fill: None,
        has_fill: true,
        stroke: None,
        has_stroke: false,
        width: 1.0,
        miter: 4.0,
        dashes: None,
        has_ends: false,
        is_turned: false,
        is_fixed: false,
        sheets: 0,
        zoom: 1.0,
        space: 1.0,
    };
    sum.part(document.root_element(), &around)?;
    Ok(sum.all)
}

/// Whether it's one of the few things that a drawing may have, wherever it stands.
fn is_allowed(node: Node) -> bool {
    let name = node.tag_name().name();
    let has = |name: &str| node.attribute(name).is_some_and(|value| value != "none");
    let stops = || node.children().filter(Node::is_element).count();
    let style = node.attribute("style").unwrap_or_default();
    // These mix a part with what is under it, or draw it on a sheet of its own.
    let blends = style.split(';').any(|one| {
        let (name, value) = one.split_once(':').unwrap_or((one, ""));
        ["blend", "filter", "isolation", "mask"]
            .iter()
            .any(|word| name.contains(word))
            && !matches!(value, "auto" | "none" | "normal")
    });
    ELEMENTS.contains(&name)
        && !NEVER.iter().any(|name| has(name))
        && !blends
        && match name {
            "linearGradient" | "radialGradient" => stops() <= MOST_STOPS,
            // One shape, or a few that are only put side by side, and nothing that is cut out once more.
            "clipPath" => !node.descendants().any(|part| part.has_attribute("clip-path")),
            _ => true,
        }
}

type Done = Result<(), Wrong>;

impl<'a> Sum<'a, '_> {
    fn add(&mut self, cost: Cost) -> Done {
        let all = &mut self.all;
        all.parts += cost.parts;
        all.points += cost.points;
        all.edges += cost.edges;
        all.crossings += cost.crossings;
        all.painted += cost.painted;
        all.stops += cost.stops;
        // What isn't a number doesn't fit either.
        if all.share() <= self.most {
            Ok(())
        } else {
            Err(TOO_MUCH)
        }
    }

    fn led_to(&self, value: &str) -> Option<Node<'a, 'a>> {
        let id = value.strip_prefix("url(#")?.split_once(')')?.0;
        self.ids.get(id).copied()
    }

    /// The part that a `use` shows, or that a gradient has its colors from.
    fn shown(&self, node: Node) -> Option<Node<'a, 'a>> {
        self.ids.get(node.attribute("href")?.strip_prefix('#')?).copied()
    }

    fn part(&mut self, node: Node<'a, 'a>, around: &Around<'a>) -> Done {
        self.work.spend(1)?;
        self.add(Cost {
            parts: 1.0,
            ..Cost::default()
        })?;
        let name = node.tag_name().name();
        if matches!(
            name,
            "clipPath" | "defs" | "linearGradient" | "radialGradient" | "symbol"
        ) {
            return Ok(());
        }
        if self.open.contains(&node.id()) {
            return Err(Wrong::Found(Found::Loop));
        }
        if self.open.len() >= DEEPEST {
            return Err(Wrong::Found(Found::TooDeep));
        }
        self.open.push(node.id());
        let mut now = self.handed(node, around);
        self.sheets(node, &mut now)?;
        match name {
            "svg" => self.fit(node, now, None)?,
            "use" => {
                if let Some(shown) = self.shown(node) {
                    if matches!(shown.tag_name().name(), "svg" | "symbol") {
                        self.open_once(shown)?;
                        let mut inside = self.handed(shown, &now);
                        self.sheets(shown, &mut inside)?;
                        self.fit(shown, inside, Some(node))?;
                        self.open.pop();
                    } else {
                        self.part(shown, &now)?;
                    }
                }
            }
            "g" | "switch" => self.children(node, &now)?,
            _ => self.shape(node, &now)?,
        }
        self.open.pop();
        Ok(())
    }

    fn open_once(&mut self, node: Node) -> Done {
        if self.open.contains(&node.id()) {
            return Err(Wrong::Found(Found::Loop));
        }
        self.open.push(node.id());
        Ok(())
    }

    fn children(&mut self, node: Node<'a, 'a>, around: &Around<'a>) -> Done {
        node.children()
            .filter(Node::is_element)
            .try_for_each(|child| self.part(child, around))
    }

    /// What is handed down by an element.
    fn handed(&self, node: Node<'a, 'a>, around: &Around<'a>) -> Around<'a> {
        let mut now = *around;
        if let Some(transform) = node.attribute("transform") {
            now.zoom *= transform::larger(transform);
            now.is_turned |= transform::turns(transform);
        }
        if let Some(fill) = node.attribute("fill") {
            now.has_fill = fill != "none";
            now.fill = self.led_to(fill);
        }
        if let Some(stroke) = node.attribute("stroke") {
            now.has_stroke = stroke != "none";
            now.stroke = self.led_to(stroke);
        }
        if let Some(width) = node.attribute("stroke-width") {
            now.width = length(width, &now);
        }
        if let Some(ends) = node.attribute("stroke-linecap") {
            now.has_ends = ends != "butt";
        }
        if let Some(miter) = node.attribute("stroke-miterlimit") {
            now.miter = number::read(miter).unwrap_or(f64::INFINITY);
        }
        if let Some(effect) = node.attribute("vector-effect") {
            now.is_fixed = effect == "non-scaling-stroke";
        }
        if let Some(dashes) = node.attribute("stroke-dasharray") {
            // How long two of them are together, on average. None when it's a plain line.
            let lengths: Vec<f64> = dashes
                .split(' ')
                .filter(|_| dashes != "none")
                .map(|dash| length(dash, &now))
                .collect();
            let all: f64 = lengths.iter().sum();
            #[allow(clippy::cast_precision_loss)] // There are never so many.
            let apart = 2.0 * all / lengths.len() as f64;
            now.dashes = (all > 0.0).then_some(apart);
        }
        now
    }

    /// A part that is see-through as a whole, or cut out, is drawn on a sheet of its own first.
    fn sheets(&mut self, node: Node<'a, 'a>, around: &mut Around<'a>) -> Done {
        let is_clear = node.attribute("opacity").is_some_and(|opacity| opacity != "1");
        let clip = node.attribute("clip-path").and_then(|value| self.led_to(value));
        around.sheets += usize::from(is_clear) + usize::from(clip.is_some());
        if around.sheets > MOST_SHEETS {
            return Err(TOO_MUCH);
        }
        if is_clear {
            let covered = match node.tag_name().name() {
                "g" | "svg" | "switch" | "symbol" | "use" => 1.0,
                _ => {
                    let reach = if around.has_stroke { reach(around) } else { 0.0 };
                    covered(outline(node, around).sides(), reach, around)
                }
            };
            self.add(Cost {
                painted: SHEET * covered,
                ..Cost::default()
            })?;
        }
        clip.map_or(Ok(()), |clip| self.cut_out(clip, around))
    }

    /// What something is cut out with. It can be larger than what is cut out, so it counts as the whole drawing.
    fn cut_out(&mut self, clip: Node<'a, 'a>, around: &Around<'a>) -> Done {
        let mut cost = Cost {
            painted: SHEET,
            ..Cost::default()
        };
        for part in clip.descendants().skip(1).filter(Node::is_element) {
            // It's the same shape each time, however it's reached.
            let shape = match part.tag_name().name() {
                "use" => self.shown(part).unwrap_or(part),
                _ => part,
            };
            if shape.tag_name().name() == "use" || shape.children().any(|child| child.is_element()) {
                return Err(TOO_MUCH);
            }
            let outline = outline(shape, around);
            self.work.spend(1 + outline.pieces())?;
            cost.parts += 1.0;
            cost.points += outline.points;
            cost.edges += outline.points;
            cost.crossings += outline.deepest(0.0).powi(2);
        }
        if cost.points > MOST_CUT {
            return Err(TOO_MUCH);
        }
        self.add(cost)
    }

    /// How much larger what is in a part becomes to fit into its place. `place` can say the size instead of the part.
    fn fit(&mut self, node: Node<'a, 'a>, mut around: Around<'a>, place: Option<Node<'a, 'a>>) -> Done {
        let side = |name: &str| {
            let said = place.and_then(|place| place.attribute(name));
            said.or_else(|| node.attribute(name))
                .map_or(around.space, |side| length(side, &around))
        };
        let (mut width, mut height) = (side("width"), side("height"));
        if node.parent_element().is_none() {
            let longest = width.max(height);
            (width, height) = (width / longest, height / longest);
        } else if around.is_turned && node.attribute("overflow") != Some("visible") {
            // What goes over its sides is cut off. When they stand askew, that takes a sheet, like any other cut.
            around.sheets += 1;
            if around.sheets > MOST_SHEETS {
                return Err(TOO_MUCH);
            }
            self.add(Cost {
                painted: SHEET * covered([width, height], 0.0, &around),
                ..Cost::default()
            })?;
        }
        if let Some(seen) = node.attribute("viewBox") {
            let [_, _, wide, high] = number::list(seen).unwrap_or_default()[..] else {
                return Err(TOO_MUCH);
            };
            around.zoom *= (width / wide).max(height / high);
            around.space = wide.max(high);
        } else {
            around.space = width.max(height);
        }
        self.children(node, &around)
    }

    fn shape(&mut self, node: Node<'a, 'a>, around: &Around<'a>) -> Done {
        let outline = outline(node, around);
        self.work.spend(outline.pieces())?;
        let sides = outline.sides();
        // An edge that is longer than the drawing is cut off at both ends of it.
        let edges = (outline.length * around.zoom).min(outline.points.max(4.0) * 3.0);
        // Browsers follow a curve in more steps the longer it is, also where nobody sees it. The first is for a curve as long
        // as the drawing is wide.
        let points = outline
            .points
            .max((outline.points * outline.length * around.zoom).sqrt());
        let mut cost = Cost::default();
        if around.has_fill {
            cost.points += points;
            cost.edges += edges;
            cost.crossings += outline.deepest(0.0).powi(2);
            self.paint(around.fill, covered(sides, 0.0, around), &mut cost);
        }
        if around.has_stroke {
            // A line has two sides.
            cost.points += 2.0 * points;
            cost.edges += 2.0 * edges;
            cost.crossings += (2.0 * outline.deepest(reach(around))).powi(2);
            self.paint(around.stroke, covered(sides, reach(around), around), &mut cost);
            let width = wide(around);
            if around.has_ends {
                let (dots, deepest) = outline.dots(width * std::f64::consts::FRAC_1_SQRT_2);
                add_short(dots, deepest, width * around.zoom, &mut cost);
            }
            if let Some(apart) = around.dashes {
                let length = outline
                    .length
                    .max(node.attribute("pathLength").map_or(0.0, |text| length(text, around)));
                // Those that are always as long on the screen can be any number.
                let dashes = if around.is_fixed { f64::INFINITY } else { length / apart };
                cost.points += DASH * dashes;
                // On a straight line, all of them can be in the same rows.
                add_short(dashes, dashes, width * around.zoom, &mut cost);
            }
        }
        self.add(cost)
    }

    fn paint(&self, paint: Option<Node<'a, 'a>>, covered: f64, cost: &mut Cost) {
        let Some(gradient) = paint else {
            cost.painted += covered;
            return;
        };
        // The colors can be those of another one, and of one more.
        let (mut from, mut times) = (Some(gradient), GRADIENT);
        for _ in 0..DEEPEST {
            let Some(one) = from else {
                cost.painted += times * covered;
                return;
            };
            if one.attribute("spreadMethod").is_some_and(|spread| spread != "pad") {
                times = REPEATED;
            }
            #[allow(clippy::cast_precision_loss)] // There are never so many.
            let stops = one.children().filter(Node::is_element).count() as f64;
            cost.stops += 1.0 + stops;
            from = self.shown(one);
        }
        cost.stops = f64::INFINITY;
    }
}

/// A length in the numbers that count there. One that is as many letters long is any length, because there are no letters.
fn length(text: &str, around: &Around) -> f64 {
    let read = |text: &str| number::read(text).map_or(f64::INFINITY, f64::abs);
    match text.strip_suffix('%') {
        Some(percent) => read(percent) * around.space / 100.0,
        None => read(text),
    }
}

/// How wide a line is.
fn wide(around: &Around) -> f64 {
    if around.is_fixed {
        // As if the drawing were shown as small as an icon.
        around.width / SMALLEST_SHOWN / around.zoom
    } else {
        around.width
    }
}

/// How far a line goes to both sides of what it follows.
fn reach(around: &Around) -> f64 {
    wide(around) / 2.0 * around.miter.max(std::f64::consts::SQRT_2)
}

/// So many dots or dashes of one line, each `width` widths of the drawing long across it. Up to `deepest` of them are in
/// the same row. Each has two sides, which are only in the rows that it covers itself.
fn add_short(count: f64, deepest: f64, width: f64, cost: &mut Cost) {
    if count > 0.0 {
        let edges = 2.0 * count * width;
        cost.edges += edges;
        cost.crossings += edges * 2.0 * deepest;
    }
}

/// What part of the drawing something covers that has these sides, and is this much wider to all of them.
fn covered(sides: [f64; 2], reach: f64, around: &Around) -> f64 {
    let [wide, high] = sides.map(|side| ((side + 2.0 * reach) * around.zoom).min(1.0));
    let covered = wide * high;
    if covered.is_nan() { 1.0 } else { covered }
}

fn outline(node: Node, around: &Around) -> Outline {
    let side = |name: &str| node.attribute(name).map(|text| length(text, around));
    let or_nothing = |name: &str| side(name).unwrap_or(0.0);
    match node.tag_name().name() {
        "path" => Outline::of_path(node.attribute("d").unwrap_or_default()),
        "polygon" | "polyline" => Outline::of_points(node.attribute("points").unwrap_or_default()),
        "line" => {
            let sides = [or_nothing("x1") + or_nothing("x2"), or_nothing("y1") + or_nothing("y2")];
            Outline::plain(2.0, sides[0] + sides[1], sides)
        }
        "rect" => {
            let sides = [or_nothing("width"), or_nothing("height")];
            Outline::plain(8.0, 2.0 * (sides[0] + sides[1]), sides)
        }
        "circle" => Outline::plain(8.0, or_nothing("r") * std::f64::consts::TAU, [or_nothing("r") * 2.0; 2]),
        _ => {
            // One that isn't said is as long as the other.
            let radius = |name: &str, other: &str| side(name).unwrap_or(or_nothing(other)) * 2.0;
            let sides = [radius("rx", "ry"), radius("ry", "rx")];
            Outline::plain(8.0, (sides[0] + sides[1]) * std::f64::consts::PI, sides)
        }
    }
}
