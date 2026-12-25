//! How a part is moved, turned and made larger. It can be said in two languages, one for attributes and one for styles.
//! What is written is the first, with nothing in it but plain numbers.

use super::css::Token;
use super::number;
use super::value::{degrees, inside, pixels, plain};

/// How many numbers each step can have.
fn is_right(name: &str, values: &[f64]) -> bool {
    match name {
        "matrix" => values.len() == 6,
        "translate" | "scale" => matches!(values.len(), 1 | 2),
        "rotate" => matches!(values.len(), 1 | 3),
        "skewX" | "skewY" => values.len() == 1,
        _ => false,
    }
}

fn add(text: &mut String, name: &str, values: &[f64]) -> Option<()> {
    if !is_right(name, values) {
        return None;
    }
    text.push_str(name);
    text.push('(');
    number::write_list(text, values);
    text.push(')');
    Some(())
}

/// The steps in an attribute, one after the other. None when a browser wouldn't understand one of them, because then it
/// follows none.
fn steps(text: &str) -> Option<Vec<(&str, Vec<f64>)>> {
    let mut steps = Vec::new();
    let mut rest = text.trim_matches(number::is_space);
    while !rest.is_empty() {
        let (step, after) = rest.split_once(')')?;
        let (name, values) = step.split_once('(')?;
        let (name, values) = (name.trim_end_matches(number::is_space), number::list(values)?);
        if !is_right(name, &values) {
            return None;
        }
        steps.push((name, values));
        rest = after.trim_start_matches(number::is_space);
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start_matches(number::is_space);
            if rest.is_empty() {
                return None;
            }
        }
    }
    Some(steps)
}

/// An attribute, written anew.
pub fn attribute(text: &str) -> Option<String> {
    let mut written = String::new();
    for (name, values) in steps(text)? {
        add(&mut written, name, &values)?;
    }
    Some(written)
}

/// The same from the value in a style, where numbers have units.
pub fn style(tokens: &[Token]) -> Option<String> {
    let mut written = String::new();
    if matches!(tokens, [Token::Word(word)] if word.eq_ignore_ascii_case("none")) {
        return Some(written);
    }
    let mut rest = tokens;
    while let [first, after @ ..] = rest {
        rest = after;
        let name = match first {
            Token::Space => continue,
            Token::Function(name) => name.as_str(),
            _ => return None,
        };
        let values = inside(&mut rest)?;
        let values = super::css::split(values, ',').map(super::css::trim);
        let values: Vec<&Token> = values
            .map(|value| if let [value] = value { Some(value) } else { None })
            .collect::<Option<_>>()?;
        let all = |read: fn(&Token) -> Option<f64>| values.iter().map(|value| read(value)).collect::<Option<Vec<_>>>();
        let one =
            |read: fn(&Token) -> Option<f64>| all(read).filter(|values| values.len() == 1).map(|values| values[0]);
        // Only 0 needs no unit.
        let moved = |token: &Token| pixels(token).filter(|length| *length == 0.0 || plain(token).is_none());
        match name {
            "matrix" => add(&mut written, "matrix", &all(plain)?)?,
            "translate" => add(&mut written, "translate", &all(moved)?)?,
            "translatex" => add(&mut written, "translate", &[one(moved)?])?,
            "translatey" => add(&mut written, "translate", &[0.0, one(moved)?])?,
            "scale" => add(&mut written, "scale", &all(plain)?)?,
            "scalex" => add(&mut written, "scale", &[one(plain)?, 1.0])?,
            "scaley" => add(&mut written, "scale", &[1.0, one(plain)?])?,
            "rotate" => add(&mut written, "rotate", &[one(degrees)?])?,
            "skewx" => add(&mut written, "skewX", &[one(degrees)?])?,
            "skewy" => add(&mut written, "skewY", &[one(degrees)?])?,
            _ => return None,
        }
    }
    Some(written)
}

/// How many times longer a line can become.
pub fn larger(text: &str) -> f64 {
    most(text).0
}

/// Whether a shape with straight sides can stand askew afterwards.
pub fn turns(text: &str) -> bool {
    let is_there = |value: f64| value.abs() > 1e-9;
    steps(text).is_none_or(|steps| {
        steps.iter().any(|(name, values)| match (*name, &values[..]) {
            ("rotate", [angle, ..]) => is_there(angle % 90.0),
            ("skewX" | "skewY", [angle]) => is_there(*angle),
            ("matrix", [a, b, c, d, ..]) => (is_there(*a) || is_there(*d)) && (is_there(*b) || is_there(*c)),
            _ => false,
        })
    })
}

/// How many times longer a line can become, and how far a point can be moved that was at the start.
pub fn most(text: &str) -> (f64, f64) {
    let Some(steps) = steps(text) else {
        return (f64::INFINITY, f64::INFINITY);
    };
    let mut all = (1.0, 0.0);
    for (name, values) in &steps {
        let far = |values: &[f64]| values.iter().map(|value| value.abs()).sum::<f64>();
        let (larger, moved) = match (*name, &values[..]) {
            ("scale", [both]) => (both.abs(), 0.0),
            ("scale", [across, down]) => (across.abs().max(down.abs()), 0.0),
            ("skewX" | "skewY", [angle]) => (1.0 + angle.to_radians().tan().abs(), 0.0),
            ("matrix", [a, b, c, d, across, down]) => {
                let all = a * a + b * b + c * c + d * d;
                let area = a * d - b * c;
                let larger = f64::midpoint(all, (all * all - 4.0 * area * area).max(0.0).sqrt()).sqrt();
                (larger, across.abs().max(down.abs()))
            }
            ("rotate", [_, middle @ ..]) => (1.0, 2.0 * far(middle)),
            ("translate", [across, down]) => (1.0, across.abs().max(down.abs())),
            (_, moved) => (1.0, far(moved)),
        };
        all = (all.0 * larger, all.1 + all.0 * moved);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::{attribute, larger, most, turns};

    #[test]
    fn some_transforms_turn() {
        for text in ["rotate(9)", "scale(2)skewX(1)", "skewY(9)", "matrix(.9 .1 -.1 .9 3 3)"] {
            assert!(turns(text), "{text}");
        }
        for text in [
            "",
            "rotate(-90 5 5)",
            "scale(2)translate(3)",
            "matrix(-1 0 0 1 5 5)",
            "matrix(0 1 -1 0 0 0)",
        ] {
            assert!(!turns(text), "{text}");
        }
    }

    #[test]
    fn a_transform_is_understood_as_a_whole_or_not_at_all() {
        for (text, expected, times) in [
            ("", "", 1.0),
            ("translate(1e3 5)", "translate(1000 5)", 1.0),
            (" rotate ( 45 10,10 ) , scale(.5)\n", "rotate(45 10 10)scale(.5)", 0.5),
            ("matrix(-1 0 0 1 20 0)", "matrix(-1 0 0 1 20 0)", 1.0),
            ("translate(1-3)", "translate(1 -3)", 1.0),
            ("scale(3) rotate(5) scale(-2 1)", "scale(3)rotate(5)scale(-2 1)", 6.0),
        ] {
            assert_eq!(attribute(text).as_deref(), Some(expected), "{text}");
            assert_eq!(attribute(expected).as_deref(), Some(expected));
            assert!((larger(expected) - times).abs() < 1e-9, "{text}");
        }
        let far = |text| most(text).1;
        assert!((far("translate(3 -5)scale(10)translate(2)") - 25.0).abs() < 1e-9);
        assert!((far("rotate(180 10 0)") - 20.0).abs() < 1e-9);
        assert!(larger("skewX(80)") > 5.0);
        assert!((larger("matrix(1 0 5 1 0 0)") - 5.19).abs() < 0.01);
        for text in [
            "scale(1,1,1)",
            "matrix(1 0 0 1)",
            "scale(nan)",
            "scale(2",
            "2",
            "scale()",
            "Scale(2)",
            "scale(1),",
            "scale(1,)",
            "scale(1)x",
            "translate(1px 2px)",
        ] {
            assert_eq!(attribute(text), None, "{text}");
        }
    }
}
