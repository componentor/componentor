//! The lines of a path, a `polygon` and a `polyline`: read as browsers do, up to the first mistake, and written with
//! plain steps only. A curve that says "go on as the last one did" (`T` and `S`) gets the points that it means, so nobody
//! has to calculate them again.

use super::number;

/// One step, as it's written. `values` has as many numbers as `letter` takes.
#[derive(Debug, Clone, Copy)]
struct Step {
    letter: u8,
    values: [f64; 7],
}

const fn takes(letter: u8) -> Option<usize> {
    Some(match letter.to_ascii_uppercase() {
        b'Z' => 0,
        b'H' | b'V' => 1,
        b'M' | b'L' | b'T' => 2,
        b'S' | b'Q' => 4,
        b'C' => 6,
        b'A' => 7,
        _ => return None,
    })
}

/// The steps of a path. `T` and `S` are `Q` and `C` here.
struct Steps<'a> {
    numbers: Numbers<'a>,
    /// None before the first one.
    letter: Option<u8>,
    /// From the last point back to the one that bent the curve before it, and which kind of curve that was.
    bend: Option<(u8, [f64; 2])>,
    /// Where the line is, and where it began, to know what `T` means in a path that isn't relative.
    at: [f64; 2],
    start: [f64; 2],
}

impl<'a> Steps<'a> {
    const fn new(line: &'a str) -> Self {
        Self {
            numbers: Numbers(line.as_bytes()),
            letter: None,
            bend: None,
            at: [0.0; 2],
            start: [0.0; 2],
        }
    }
}

impl Iterator for Steps<'_> {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        let letter = match (self.numbers.command(), self.letter) {
            (Some(letter), None) if !matches!(letter, b'M' | b'm') => return None,
            (Some(letter), _) => letter,
            // More points without a letter go on as before. After `M` they are lines.
            (None, Some(b'M')) => b'L',
            (None, Some(b'm')) => b'l',
            (None, Some(b'Z' | b'z') | None) => return None,
            (None, Some(letter)) => letter,
        };
        let count = takes(letter)?;
        let kind = letter.to_ascii_uppercase();
        let mut values = [0.0; 7];
        for (index, value) in values[..count].iter_mut().enumerate() {
            // The two yes or no of an arc can stand together, as in `a1 1 0 01.5 2`.
            *value = self.numbers.next(kind == b'A' && matches!(index, 3 | 4))?;
        }
        self.letter = Some(letter);
        let is_relative = letter.is_ascii_lowercase();
        let origin = if is_relative { [0.0; 2] } else { self.at };
        // How `T` and `S` begin: opposite to how the last curve of the same kind ended.
        let mirrored = |of: u8| match self.bend {
            Some((kind, [x, y])) if kind == of => [origin[0] - x, origin[1] - y],
            _ => origin,
        };
        let mut step = Step { letter, values };
        let case = |letter: u8| {
            if is_relative {
                letter.to_ascii_lowercase()
            } else {
                letter
            }
        };
        match kind {
            b'T' => {
                let [x, y] = mirrored(b'Q');
                step.letter = case(b'Q');
                step.values = [x, y, values[0], values[1], 0.0, 0.0, 0.0];
            }
            b'S' => {
                let [x, y] = mirrored(b'C');
                step.letter = case(b'C');
                step.values = [x, y, values[0], values[1], values[2], values[3], 0.0];
            }
            _ => {}
        }
        let values = &step.values;
        let base = if is_relative { self.at } else { [0.0; 2] };
        let to = match step.letter.to_ascii_uppercase() {
            b'Z' => self.start,
            b'H' => [base[0] + values[0], self.at[1]],
            b'V' => [self.at[0], base[1] + values[0]],
            b'M' | b'L' => [base[0] + values[0], base[1] + values[1]],
            b'Q' => [base[0] + values[2], base[1] + values[3]],
            b'C' => [base[0] + values[4], base[1] + values[5]],
            _ => [base[0] + values[5], base[1] + values[6]],
        };
        self.bend = match step.letter.to_ascii_uppercase() {
            b'Q' => Some((b'Q', [base[0] + values[0] - to[0], base[1] + values[1] - to[1]])),
            b'C' => Some((b'C', [base[0] + values[2] - to[0], base[1] + values[3] - to[1]])),
            _ => None,
        };
        self.at = to;
        if kind == b'M' {
            self.start = to;
        }
        Some(step)
    }
}

/// A path, written anew. Empty when it draws nothing.
pub fn path(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    for step in Steps::new(line) {
        text.push(char::from(step.letter));
        let count = takes(step.letter).unwrap_or(0);
        number::write_list(&mut text, &step.values[..count]);
    }
    text
}

/// The points of a polygon, written anew.
pub fn points(line: &str) -> String {
    let mut numbers = Numbers(line.as_bytes());
    let mut text = String::with_capacity(line.len());
    while let (Some(x), Some(y)) = (numbers.next(false), numbers.next(false)) {
        if !text.is_empty() {
            text.push(' ');
        }
        number::write_list(&mut text, &[x, y]);
    }
    text
}

/// How much a line is to draw.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    /// From where to where each piece goes, in both directions. A drawing can be turned, so both count.
    across: Vec<(f64, f64)>,
    down: Vec<(f64, f64)>,
    /// Pieces that go nowhere. With round or square ends, a line shows each as a dot that is as wide as it is.
    dots: [Vec<(f64, f64)>; 2],
    /// How many points it has.
    pub points: f64,
    /// At least how long it is.
    pub length: f64,
    sides: [f64; 2],
}

impl Outline {
    /// Of a path that was written here.
    pub fn of_path(line: &str) -> Self {
        let mut outline = Self::default();
        let (mut at, mut start) = ([0.0; 2], [0.0; 2]);
        // How long everything was when this piece began, once it has gone anywhere, even if that is where it was.
        let mut began = None;
        for step in Steps::new(line) {
            outline.points += 1.0;
            if step.letter.eq_ignore_ascii_case(&b'M') {
                outline.dot(start, began.take());
            } else {
                began = began.or(Some(outline.length));
            }
            let values = &step.values;
            let base = if step.letter.is_ascii_lowercase() { at } else { [0.0; 2] };
            let point = |index: usize| [base[0] + values[index], base[1] + values[index + 1]];
            let to = match step.letter.to_ascii_uppercase() {
                b'M' => {
                    // A shape is filled as if it were closed.
                    outline.add(at, start);
                    start = point(0);
                    at = start;
                    continue;
                }
                b'Z' => start,
                b'H' => [base[0] + values[0], at[1]],
                b'V' => [at[0], base[1] + values[0]],
                b'L' => point(0),
                // Curves are read as the lines between their points, which are never shorter.
                b'Q' => {
                    outline.add(at, point(0));
                    at = point(0);
                    point(2)
                }
                b'C' => {
                    outline.add(at, point(0));
                    outline.add(point(0), point(2));
                    at = point(2);
                    point(4)
                }
                _ => {
                    outline.arc(at, point(5), step.values);
                    at = point(5);
                    continue;
                }
            };
            outline.add(at, to);
            at = to;
        }
        outline.dot(start, began);
        outline.add(at, start);
        outline
    }

    pub fn of_points(line: &str) -> Self {
        let mut outline = Self::default();
        let mut numbers = Numbers(line.as_bytes());
        let mut first = None;
        let mut last = None;
        while let (Some(x), Some(y)) = (numbers.next(false), numbers.next(false)) {
            outline.points += 1.0;
            if let Some(last) = last {
                outline.add(last, [x, y]);
            }
            first = first.or(Some([x, y]));
            last = Some([x, y]);
        }
        if let (Some(first), Some(last)) = (first, last) {
            outline.dot(first, (outline.points > 1.0).then_some(0.0));
            outline.add(last, first);
        }
        outline
    }

    /// Of a shape with so many points that has no tangles.
    pub fn plain(points: f64, length: f64, sides: [f64; 2]) -> Self {
        Self {
            points,
            length,
            sides,
            ..Self::default()
        }
    }

    /// How many steps it takes to go through it.
    pub fn pieces(&self) -> u64 {
        (self.across.len() + self.dots[0].len()) as u64
    }

    /// How wide and how high it is.
    pub fn sides(&self) -> [f64; 2] {
        let side = |pieces: &[(f64, f64)], dots: &[(f64, f64)]| {
            let all = || pieces.iter().chain(dots);
            let low = all().map(|(from, _)| *from).fold(f64::INFINITY, f64::min);
            let high = all().map(|(_, to)| *to).fold(f64::NEG_INFINITY, f64::max);
            (high - low).max(0.0)
        };
        if self.pieces() == 0 {
            self.sides
        } else {
            [side(&self.across, &self.dots[0]), side(&self.down, &self.dots[1])]
        }
    }

    fn add(&mut self, from: [f64; 2], to: [f64; 2]) {
        if from != to {
            self.length += (to[0] - from[0]).hypot(to[1] - from[1]);
            self.across.push((from[0].min(to[0]), from[0].max(to[0])));
            self.down.push((from[1].min(to[1]), from[1].max(to[1])));
        }
    }

    /// A piece that was here all the time, if it's no longer than when it `began`.
    #[allow(clippy::float_cmp)] // Nothing was added.
    fn dot(&mut self, [across, down]: [f64; 2], began: Option<f64>) {
        if began == Some(self.length) {
            self.dots[0].push((across, across));
            self.dots[1].push((down, down));
        }
    }

    /// How many dots there are, and how many are in the same place at most, when each is `wider` to both sides.
    #[allow(clippy::cast_precision_loss)] // There are never so many.
    pub fn dots(&self, wider: f64) -> (f64, f64) {
        let [across, down] = &self.dots;
        (across.len() as f64, deepest(across, wider).max(deepest(down, wider)))
    }

    /// An arc goes out to one of its sides and comes back: not further than it's wide when it's the short way around,
    /// or as many times that as its ellipse is longer than wide. Otherwise it's as far as the whole ellipse goes.
    fn arc(&mut self, from: [f64; 2], to: [f64; 2], values: [f64; 7]) {
        let width = (to[0] - from[0]).hypot(to[1] - from[1]);
        let (rx, ry) = (values[0].abs(), values[1].abs());
        if rx == 0.0 || ry == 0.0 {
            return self.add(from, to);
        }
        let whole = (rx.max(ry) * 2.0).max(width);
        let is_short = values[3] == 0.0;
        let out = if is_short {
            (width * (rx.max(ry) / rx.min(ry))).min(whole)
        } else {
            whole
        };
        let low = [from[0].min(to[0]) - out, from[1].min(to[1]) - out];
        let high = [from[0].max(to[0]) + out, from[1].max(to[1]) + out];
        self.add(low, high);
        self.add(low, high);
    }

    /// How many pieces there are at the place with the most of them, when each is `wider` to both sides. Browsers draw
    /// row by row, and in each row they compare everything that crosses it.
    pub fn deepest(&self, wider: f64) -> f64 {
        deepest(&self.across, wider).max(deepest(&self.down, wider))
    }
}

fn deepest(pieces: &[(f64, f64)], wider: f64) -> f64 {
    // One that runs along a row is in none.
    let pieces = pieces.iter().filter(|(from, to)| wider > 0.0 || from != to);
    let (mut starts, mut ends): (Vec<f64>, Vec<f64>) = pieces.map(|(from, to)| (from - wider, to + wider)).unzip();
    starts.sort_unstable_by(f64::total_cmp);
    ends.sort_unstable_by(f64::total_cmp);
    let (mut open, mut most, mut ended) = (0.0, 0.0, 0);
    for start in starts {
        while ends.get(ended).is_some_and(|end| *end <= start) {
            ended += 1;
            open -= 1.0;
        }
        open += 1.0;
        most = f64::max(most, open);
    }
    most
}

/// The numbers and letters of a path.
struct Numbers<'a>(&'a [u8]);

impl Numbers<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\t' | b'\n' | b'\r' | 0x0c, rest @ ..] = self.0 {
            self.0 = rest;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let [first, rest @ ..] = self.0 else { return None };
        if !first.is_ascii_alphabetic() {
            return None;
        }
        self.0 = rest;
        Some(*first)
    }

    fn next(&mut self, flag: bool) -> Option<f64> {
        self.skip();
        if flag {
            let [first @ (b'0' | b'1'), rest @ ..] = self.0 else {
                return None;
            };
            self.0 = rest;
            return Some(f64::from(first - b'0'));
        }
        let (number, length) = number::first(self.0)?;
        self.0 = &self.0[length..];
        Some(number)
    }
}

#[cfg(test)]
mod tests {
    use super::{Outline, path, points};

    #[test]
    fn a_path_is_written_with_plain_steps() {
        for (line, expected) in [
            ("", ""),
            ("M0 0H9V9H0Z", "M0 0H9V9H0Z"),
            ("m0,0 9,0 0,9-9 0z", "m0 0l9 0l0 9l-9 0z"),
            ("M0 0l1.5.5-1e1.5", "M0 0l1.5 .5l-10 .5"),
            // Numbers without anything between them.
            ("M0 0a4 4 0 018 0", "M0 0a4 4 0 0 1 8 0"),
            // Curves that go on as the last one did.
            ("M0 0Q5 1 1 0T2 0 3 0", "M0 0Q5 1 1 0Q-3 -1 2 0Q7 1 3 0"),
            ("m0 0q5 1 1 0t1 0", "m0 0q5 1 1 0q-4 -1 1 0"),
            ("M1 1T2 2", "M1 1Q1 1 2 2"),
            ("M0 0C1 1 2 2 3 1S5 5 6 6", "M0 0C1 1 2 2 3 1C4 0 5 5 6 6"),
            ("m0 0c1 1 2 2 3 1s2 4 3 5", "m0 0c1 1 2 2 3 1c1 -1 2 4 3 5"),
            // Another kind of curve before it says nothing.
            ("M0 0C1 1 2 2 3 1T5 5", "M0 0C1 1 2 2 3 1Q3 1 5 5"),
            // What isn't a line ends it, as in a browser.
            ("M0 0L9 9 x 5 5L0 0", "M0 0L9 9"),
            ("M0 0L9 9 8", "M0 0L9 9"),
            ("L1 1", ""),
            ("M0 0H9z 5 5", "M0 0H9z"),
        ] {
            assert_eq!(path(line), expected, "{line:?}");
            assert_eq!(path(expected), expected);
        }
        assert_eq!(points("0,0 9-1\n5 5 7"), "0 0 9 -1 5 5");
    }

    #[test]
    fn a_piece_that_goes_nowhere_is_a_dot() {
        for (line, count) in [
            ("M1 1", 0.0),
            ("M1 1M2 2", 0.0),
            ("M1 1z", 1.0),
            ("M1 1zM2 5z", 2.0),
            ("M1 1h0v0", 1.0),
            ("M0 0L0 0M5 5l0 0m1 1h1l0 0", 2.0),
            ("M0 0H9V9H0Z", 0.0),
        ] {
            assert_eq!(Outline::of_path(line).dots(1.0).0, count, "{line}");
        }
        assert_eq!(Outline::of_points("3 3").dots(1.0).0, 0.0);
        assert_eq!(Outline::of_points("3 3 3 3").dots(1.0), (1.0, 1.0));
        let three = Outline::of_path("M0 0zM5 9zM9 0z");
        assert_eq!((three.dots(1.0), three.dots(9.0)), ((3.0, 2.0), (3.0, 3.0)));
        assert_eq!(three.sides(), [9.0, 9.0]);
    }

    #[test]
    fn a_tangled_line_is_deeper_than_a_long_one() {
        let line = |points: u32, place: fn(u32) -> (u32, u32)| {
            let points = (0..points).map(place).map(|(x, y)| format!("{x},{y} "));
            Outline::of_points(&points.collect::<String>())
        };
        assert_eq!(Outline::of_path("M0 0H9V9H0Z").deepest(0.0), 2.0);
        assert_eq!(Outline::of_path("M0 0H9V9H0Zm2 2h9v9h-9z").deepest(0.0), 4.0);
        // Next to each other, until each is so wide that they meet.
        let two = Outline::of_path("M0 0H9V9H0ZM20 20h9v9h-9z");
        assert_eq!((two.deepest(0.0), two.deepest(9.0)), (2.0, 6.0));
        // A coast, and scribbles over the whole drawing.
        assert!(line(5_000, |at| (at, at + at % 3)).deepest(0.0) < 10.0);
        let scribble = |at: u32| (at * 7_919 % 900, at * 104_729 % 900);
        assert!(line(5_000, scribble).deepest(0.0) > 2_000.0);
        // Each curve leads a little further out than the one before it.
        let growing: String = (0..2_000).map(|at| format!("T{at} {}", at % 2)).collect();
        assert!(Outline::of_path(&path(&format!("M0 0Q5 1 1 0{growing}"))).deepest(0.0) > 1_000.0);
    }
}
