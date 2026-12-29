//! The `style.css` of an element.
//!
//! It's put in the pages that have the element, so it must stay in its place: it can't ask for an address, end the
//! `<style>` that it's in, or close more than it opened. Whether every rule of it is only about the element itself is
//! for a real CSS parser to say. That one must be here before elements from others are (record 0005, decision 40).

/// What no element needs, and what could ask somebody else for something or get out of its place.
const REFUSED: [&str; 11] = [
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
];

/// The CSS on one line, without the space that only people need.
pub(super) fn read(css: &str) -> Result<String, String> {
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

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn it_gets_short_and_says_the_same() {
        let css = ".c-a { gap: 1rem; margin: 0 auto; }\n.c-a > * { min-width: 0; }\n@media (width < 9px) { .c-a { gap: 0; } }\n";
        let short = ".c-a{gap:1rem;margin:0 auto}.c-a > *{min-width:0}@media (width < 9px){.c-a{gap:0}}";
        assert_eq!(read(css).as_deref(), Ok(short));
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
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
