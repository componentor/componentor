//! The `style.css` of an element.
//!
//! It's put in the pages that have the element, so it must stay in its place: it can't ask for an address, end the
//! `<style>` that it's in, or close more than it opened. And every rule of it is about the element itself, or what is inside
//! it: it begins with the class of the element (record 0005, decision 40).
//!
//! What is read here is a small part of CSS, and everything else is refused. So nothing can mean one thing here and another
//! in a browser.

/// What no element needs, and what could ask somebody else for something or get out of its place.
const REFUSED: [&str; 13] = [
    "</",
    "<!",
    "\\",
    "/*",
    "@import",
    "@charset",
    "@layer",
    "@font-face",
    "url(",
    "src(",
    "image-set(",
    "!",
    "|",
];

/// The CSS of a file of ours without the notes in it, which nobody gets.
pub(in crate::page) fn without_notes(css: &str) -> String {
    let mut parts = css.split("/*");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once("*/").map_or("", |(_, after)| after)
    })
}

/// The CSS on one line, without the space that only people need. With `class`, every rule must be about that. Our own elements
/// come with the program, and a few of them have rules for what is around them, such as the menu that opens over a page.
pub(in crate::page) fn read(css: &str, class: Option<&str>) -> Result<String, String> {
    let lower = css.to_ascii_lowercase();
    if let Some(refused) = REFUSED.iter().find(|refused| lower.contains(**refused)) {
        return Err(format!("`{refused}` can't be in it"));
    }
    let mut depth = 0_usize;
    for letter in css.chars() {
        match letter {
            '{' => depth += 1,
            '}' => depth = depth.checked_sub(1).ok_or("it closes more than it opens")?,
            '"' | '\'' if css.matches(letter).count() % 2 == 1 => return Err("a text in it doesn't end".into()),
            _ => {}
        }
    }
    if depth > 0 {
        return Err("it opens more than it closes".into());
    }
    if let Some(class) = class {
        rules(css, class, 0)?;
    }
    let mut short = css.split_whitespace().collect::<Vec<_>>().join(" ");
    for (long, brief) in [
        (" {", "{"),
        ("{ ", "{"),
        ("; ", ";"),
        (";}", "}"),
        (" }", "}"),
        ("} ", "}"),
        (": ", ":"),
    ] {
        short = short.replace(long, brief);
    }
    // After the ones before it, one can be there that wasn't.
    Ok(short.replace(";}", "}"))
}

/// Check one rule after the other. Some can be in a `@media`.
fn rules(mut css: &str, class: &str, depth: usize) -> Result<(), String> {
    while !css.trim().is_empty() {
        let (before, rest) = css.split_once('{').ok_or("there's something after its last rule")?;
        let before = before.trim();
        balanced(before)?;
        let (inside, after) = if before.starts_with('@') {
            let word = before.split([' ', '(']).next().unwrap_or_default();
            if !["@media", "@container", "@supports"].contains(&word) || depth > 2 {
                return Err(format!("`{word}` can't be here"));
            }
            let (inside, after) = to_its_end(rest)?;
            rules(inside, class, depth + 1)?;
            (inside, after)
        } else {
            for selector in parts(before, ',') {
                is_about(selector.trim(), class)?;
            }
            let (inside, after) = rest.split_once('}').ok_or("a rule in it doesn't end")?;
            declarations(inside)?;
            (inside, after)
        };
        debug_assert!(inside.len() < css.len());
        css = after;
    }
    Ok(())
}

/// What comes before the brace that closes this, and what comes after it.
fn to_its_end(css: &str) -> Result<(&str, &str), String> {
    let mut depth = 0_usize;
    for (at, letter) in css.char_indices() {
        match letter {
            '{' => depth += 1,
            '}' if depth == 0 => return Ok((&css[..at], &css[at + 1..])),
            '}' => depth -= 1,
            _ => {}
        }
    }
    Err("it opens more than it closes".into())
}

/// Whether everything that opens closes again, in the right order, and texts have nothing in them that another reader could
/// take for the end of something. A browser would otherwise read on, past where this one stopped.
fn balanced(css: &str) -> Result<(), String> {
    let (mut open, mut quote) = (Vec::new(), None);
    for letter in css.chars() {
        match (quote, letter) {
            (Some(end), letter) if letter == end => quote = None,
            (Some(_), '\n' | '\r' | '\u{c}' | '{' | '}' | ';') => {
                return Err("a text in it has a sign that it can't have".into());
            }
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(letter),
            (None, '(') => open.push(')'),
            (None, '[') => open.push(']'),
            (None, ')' | ']') if open.pop() != Some(letter) => return Err(format!("`{letter}` closes nothing")),
            _ => {}
        }
    }
    if quote.is_some() || !open.is_empty() {
        return Err(format!(
            "{:?} doesn't end",
            css.trim().chars().take(40).collect::<String>()
        ));
    }
    Ok(())
}

/// Split at each `at` that isn't inside something. [`balanced`] has checked it.
fn parts(css: &str, at: char) -> Vec<&str> {
    let (mut found, mut from, mut depth, mut quote) = (Vec::new(), 0, 0_usize, None);
    for (place, letter) in css.char_indices() {
        match (quote, letter) {
            (Some(end), letter) => quote = (letter != end).then_some(end),
            (None, '"' | '\'') => quote = Some(letter),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            (None, letter) if letter == at && depth == 0 => {
                found.push(&css[from..place]);
                from = place + letter.len_utf8();
            }
            _ => {}
        }
    }
    found.push(&css[from..]);
    found
}

/// Whether a selector only finds the element, or what is inside it. One beside it is somebody else's.
fn is_about(selector: &str, class: &str) -> Result<(), String> {
    let no = || format!("`{selector}` must begin with `.{class}`, and be about that or what is inside it");
    let rest = selector.strip_prefix('.').and_then(|rest| rest.strip_prefix(class));
    let rest = rest
        .filter(|rest| {
            rest.is_empty() || rest.starts_with(['.', ':', '[', '>', '+', '~']) || rest.starts_with(char::is_whitespace)
        })
        .ok_or_else(no)?;
    let mut depth = 0_usize;
    for (at, letter) in rest.char_indices() {
        match letter {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '>' | '+' | '~' if depth == 0 => return if letter == '>' { Ok(()) } else { Err(no()) },
            letter if letter.is_whitespace() && depth == 0 => {
                return if rest[at..].trim_start().starts_with(['+', '~']) {
                    Err(no())
                } else {
                    Ok(())
                };
            }
            _ => {}
        }
    }
    Ok(())
}

fn declarations(css: &str) -> Result<(), String> {
    balanced(css)?;
    for one in parts(css, ';') {
        let one = one.trim();
        if one.is_empty() {
            continue;
        }
        let (name, value) = one.split_once(':').ok_or_else(|| format!("`{one}` says nothing"))?;
        let (name, value) = (name.trim().to_ascii_lowercase(), value.trim().to_ascii_lowercase());
        let is_name = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !is_name {
            return Err(format!("`{name}` isn't the name of anything"));
        }
        // It would stay in front of the page.
        if name == "position" && !["static", "relative", "absolute", "sticky"].contains(&value.as_str()) {
            return Err(format!("`position` can't be `{value}`"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn it_gets_short_and_says_the_same() {
        let css = ".c-a { gap: 1rem; margin: 0 auto; }\n.c-a > * { min-width: 0; }\n@media (width < 9px) { .c-a { gap: 0; } }\n";
        let short = ".c-a{gap:1rem;margin:0 auto}.c-a > *{min-width:0}@media (width < 9px){.c-a{gap:0}}";
        assert_eq!(read(css, Some("c-a")).as_deref(), Ok(short));
    }

    #[test]
    fn it_can_not_get_out_of_its_place() {
        for wrong in [
            ".a{}</style><script>",
            ".a{background:URL(//evil.example)}",
            "@import '//evil.example';",
            ".a{background:u\\72l(x)}",
            ".a{}}.b{",
            ".a{",
            ".a{content:\"}",
            "@layer base{a{}}",
            ".a{background:image-set('x' 1x)}",
        ] {
            assert!(read(wrong, Some("a")).is_err(), "{wrong}");
        }
    }

    #[test]
    fn every_rule_is_about_the_element() {
        for right in [
            ".a{color:red}",
            ".a.is-x:hover > p, .a [data-x='1,2'] + p{color:red;}",
            ".a:not(.b, .c) li::before{content:'a, b'}",
            "@media (width<9px){@supports (display:grid){.a{display:grid}}}",
            ".a{--x:calc((1px + 2px) * 3);position:absolute}",
        ] {
            assert!(read(right, Some("a")).is_ok(), "{right}: {:?}", read(right, Some("a")));
        }
        for wrong in [
            "p{color:red}",
            ".ab{color:red}",
            ".a,p{color:red}",
            ".a + p{color:red}",
            ".a~p{color:red}",
            ".a:hover ~ p{color:red}",
            "body:has(.a){color:red}",
            ":is(.a, p){color:red}",
            "*{color:red}",
            ".a{p{color:red}}",
            ".a{&:hover{color:red}}",
            "@keyframes a{from{color:red}}",
            "@page{margin:0}",
            "@media (width<9px){p{color:red}}",
            ".a{color:red}color",
            // A browser reads on to the end of these, and the next rule is a part of them.
            ".a{width:calc(1px}.a{color:red)}",
            ".a[x{color:red}",
            ".a{content:'}p{color:red}.a{content:'}",
            ".a{color}",
            ".a{color:red!important}",
            ".a{position:fixed}",
            ".a{--p:fixed;position:var(--p)}",
        ] {
            assert!(read(wrong, Some("a")).is_err(), "{wrong}");
        }
    }
}
