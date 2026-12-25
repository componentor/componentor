//! Whatever goes into a drawing, its copy is harmless when it's read again, and reads the same.

use componentor_pictures::{Found, Limits, Refused, make, svg};
use roxmltree::Document;

use crate::damage::Random;

const OPEN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\">";

fn drawing(inside: &str) -> String {
    format!("{OPEN}{inside}</svg>")
}

/// Every letter as a code, which CSS reads as the letter itself.
fn hidden(text: &str) -> String {
    text.chars().map(|char| format!("\\{:06x}", u32::from(char))).collect()
}

fn copy(file: &str) -> Result<String, Refused> {
    // Before it's asked what takes long to draw, because this is about what gets into a copy.
    svg::copy_of(file.as_bytes(), &Limits::default()).map(|(copy, _)| copy)
}

/// What isn't between quotes. What is there is a name, and no quote can be inside one, because nothing is written with
/// `\`.
fn bare(style: &str) -> String {
    let parts = style.split('"').enumerate();
    parts
        .filter(|(at, _)| at % 2 == 0)
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join("\"")
}

/// What a style may be made of after it was written anew. It's looked at as text, and not with the code that wrote it.
fn is_harmless_style(style: &str) -> bool {
    let style = style.to_ascii_lowercase();
    let bare = bare(&style);
    let mut parts = style.split('"').enumerate().peekable();
    let mut inside = true;
    while let Some((at, part)) = parts.next() {
        if at % 2 == 1 {
            continue;
        }
        for (place, word) in part.match_indices("url(") {
            let to = &part[place + word.len()..];
            inside &= to.starts_with('#') || (to.is_empty() && parts.peek().is_some_and(|(_, id)| id.starts_with('#')));
        }
    }
    inside
        && !style.contains(['\\', '<'])
        && !style.chars().any(char::is_control)
        && !bare.contains('@')
        && style.matches('"').count().is_multiple_of(2)
        && ![
            "src(",
            "image(",
            "image-set(",
            "cross-fade(",
            "expression(",
            "/*",
            "behavior:",
            "-moz-binding",
        ]
        .iter()
        .any(|word| bare.contains(word))
}

/// The copy has no script, leads nowhere, and is the same when it's made anew.
fn check(file: &str, copy: &str) {
    let document = Document::parse(copy).unwrap_or_else(|error| panic!("{error}: {copy}\nfrom {file}"));
    for node in document.root().descendants() {
        assert!(
            node.is_root() || node.is_element() || node.is_text(),
            "{copy}\nfrom {file}"
        );
        let name = node.tag_name().name();
        assert!(
            !matches!(name, "script" | "foreignObject" | "a" | "set" | "animate"),
            "{copy}"
        );
        if name == "style" {
            let text = node.text().unwrap_or_default();
            assert!(is_harmless_style(text), "{copy}\nfrom {file}");
            // Rules have no others inside them, and all of them end.
            let mut open = false;
            for sign in bare(text).chars().filter(|char| matches!(char, '{' | '}')) {
                assert_eq!(open, sign == '}', "{copy}\nfrom {file}");
                open = !open;
            }
            assert!(!open, "{copy}\nfrom {file}");
        }
        for attribute in node.attributes() {
            let (name, value) = (attribute.name(), attribute.value());
            assert!(!name.starts_with("on"), "{copy}\nfrom {file}");
            assert!(name != "href" || value.starts_with('#'), "{copy}\nfrom {file}");
            // The others are compared and never followed.
            if !matches!(name, "id" | "class" | "in" | "in2" | "result" | "href") {
                assert!(
                    is_harmless_style(&value.replace("/*", " ")) && (name != "style" || !bare(value).contains("/*")),
                    "{copy}\nfrom {file}"
                );
            }
            assert!(
                name == "style"
                    || !value.contains(';')
                    || matches!(name, "id" | "class" | "in" | "in2" | "result" | "href"),
                "{copy}\nfrom {file}"
            );
        }
    }
    assert_eq!(self::copy(copy).as_deref(), Ok(copy), "from {file}");
}

#[test]
fn letters_written_as_codes_never_become_a_part_of_the_style() {
    let outside = hidden(";fill:url(https://evil.example/x)");
    let rule = hidden("}*{fill:url(https://evil.example/x)}@import 'https://evil.example/y';a{b:c");
    for unit in [
        "1px", "1", "1%", "1e3", "+.5em", "#fff", "red", "rgb(1", "'a", "\"a", "url(#a",
    ] {
        for evil in [
            &outside,
            &rule,
            &hidden(" url(https://evil.example/x)"),
            &hidden("\n;x"),
            &hidden("/*"),
        ] {
            for file in [
                drawing(&format!("<rect style=\"fill:{}{evil}\"/>", unit.replace('"', "&quot;"))),
                drawing(&format!("<rect fill=\"{}{evil}\"/>", unit.replace('"', "&quot;"))),
                drawing(&format!("<style>rect{{fill:{unit}{evil}}}</style><rect/>")),
                drawing(&format!("<style>rect{evil}{{fill:red}}</style><rect/>")),
                drawing(&format!("<style>.a{evil}{{fill:red}}</style><rect/>")),
                drawing(&format!("<style>#a{evil}{{fill:red}}</style><rect/>")),
                drawing(&format!("<style>@media{evil}{{a{{fill:red}}}}</style><rect/>")),
            ] {
                if let Ok(copy) = copy(&file) {
                    check(&file, &copy);
                }
            }
        }
    }
}

/// What a value without a variable is written as could melt together with its neighbor.
#[test]
fn what_stands_next_to_each_other_stays_apart() {
    for value in [
        "var(--a,1)var(--b,e5)",
        "var(--a,1)var(--b,px)",
        "var(--a,#ff)var(--b,ff)",
        "var(--a,x)rgb(1,2,3)",
        "1\\65 5",
        "1/**/px",
        "a\u{a0}b",
        "a\\a0 b",
        "\\2d 1px",
        "\\2d\\2d a",
        "'a\u{85}b'",
    ] {
        let file = drawing(&format!("<rect style=\"stroke-width:{value};font-family:{value}\"/>"));
        check(&file, &copy(&file).unwrap());
    }
}

/// Whatever is put together, the copy is harmless and reads the same again.
#[test]
fn no_mixture_of_pieces_gets_through() {
    const PIECES: &[&str] = &[
        "fill",
        "stroke-width",
        "mask",
        "marker-mid",
        "font-family",
        "filter",
        "transform",
        "behavior",
        "a",
        "rect",
        ".b",
        "#c",
        "*",
        ">",
        "~",
        ",",
        ":",
        ":",
        ":",
        ";",
        ";",
        "{",
        "}",
        "(",
        ")",
        " ",
        "\n",
        "\t",
        "\u{a0}",
        "\u{2028}",
        "url(#c)",
        "url(",
        "url('#c')",
        "url(https://evil.example/x)",
        "https://evil.example/x",
        "@import ",
        "@media print",
        "@font-face",
        "\"",
        "'",
        "\\",
        "\\\n",
        "/*",
        "*/",
        "/",
        "!important",
        "1",
        "1px",
        "-1.5e3",
        "50%",
        "e5",
        ".5",
        "+",
        "-",
        "--",
        "--x",
        "#fff",
        "#",
        "rgb(",
        "rgb(1,2,3)",
        "var(--x,",
        "var(",
        "image-set(",
        "expression(",
        "src(",
        "<!--",
        "-->",
        "red",
        "none",
        "%",
        "é",
        "\u{feff}",
        "@",
        "$",
        "=",
        "[x]",
        "javascript:",
        "data:image/png,x",
        "%23c",
        "inherit",
    ];
    let mut random = Random(0x5eed);
    let mut copies = 0;
    for _ in 0..30_000 {
        let text = |random: &mut Random| {
            let mut text = String::new();
            for _ in 0..1 + random.below(12) {
                let piece = PIECES[random.below(PIECES.len())];
                match random.below(4) {
                    0 => text.push_str(&hidden(piece)),
                    1 => piece.chars().for_each(|char| match random.below(3) {
                        0 => text.push_str(&format!("\\{:x} ", u32::from(char))),
                        1 if !char.is_ascii_hexdigit() => text.extend(['\\', char]),
                        _ => text.push(char),
                    }),
                    _ => text.push_str(piece),
                }
            }
            text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
        };
        let (one, two, three, four) = (
            text(&mut random),
            text(&mut random),
            text(&mut random),
            text(&mut random),
        );
        let file = match random.below(6) {
            0 => format!("<rect style=\"{one}\" fill=\"{two}\"/>"),
            1 => format!("<rect style=\"fill:{one};mask:{two}\" transform=\"{three}\"/>"),
            2 => format!("<style>{one}{{fill:{two}}}{three}</style><g class=\"b\" id=\"c\"><rect/></g>"),
            3 => format!("<style>rect,{one}{{fill:{two};{three}}}</style><rect id=\"{four}\"/>"),
            4 => format!(
                "<g id=\"{one}\"/><use href=\"#{one}\"/><rect fill=\"url(#{one})\" class=\"{two}\"/><text>{three}</text>"
            ),
            _ => {
                format!("<rect id=\"c\" d=\"{one}\" in=\"{two}\" width=\"{three}\" type=\"{four}\"/><use href=\"#c\"/>")
            }
        };
        let file = drawing(&file);
        if let Ok(copy) = copy(&file) {
            copies += 1;
            check(&file, &copy);
        }
    }
    assert!(copies > 5_000, "only {copies} were accepted, so this says little");
}

fn is_too_much(file: &str) {
    match make(file.as_bytes(), &Limits::default()) {
        Err(Refused::Suspicious(found)) if found[0].found == Found::TooMuch => {}
        other => panic!(
            "{}: {:?}",
            &file[..file.len().min(200)],
            other.map(|made| made.copies[0].bytes.len())
        ),
    }
}

/// Each part keeps a list of all the names around it, so 700 KB of these took 800 MB.
#[test]
fn names_for_everything_around_are_limited() {
    let mut names = 0;
    let mut around = String::new();
    for _ in 0..12 {
        around.push_str("<g");
        for _ in 0..200 {
            around.push_str(&format!(" xmlns:a{names}=\"{names}\""));
            names += 1;
        }
        around.push('>');
    }
    is_too_much(&drawing(&format!("{around}{}", "</g>".repeat(12))));
    // Few of them, inherited by many that have one of their own.
    let few: String = (0..90).map(|name| format!(" xmlns:a{name}=\"{name}\"")).collect();
    is_too_much(&drawing(&format!(
        "<g{few}>{}</g>",
        "<g xmlns:z=\"q\"/>".repeat(20_000)
    )));
    // Bad programs write the usual ones on every part.
    let usual = "<g xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"/>";
    copy(&drawing(&usual.repeat(20_000))).unwrap();
}

/// Reading takes memory for each of these, however short it is.
#[test]
fn whatever_a_file_is_full_of_is_limited() {
    for piece in ["<!---->", "<?a?>", "<![CDATA[]]>", "a<g/>"] {
        is_too_much(&drawing(&piece.repeat(1_000_000)));
    }
    let attributes: String = (0..240).map(|name| format!(" a{name}=\"\"")).collect();
    is_too_much(&drawing(&format!("<g{attributes}/>").repeat(5_000)));
    for (before, piece, after) in [
        ("<style>", ",", "</style>"),
        ("<style>", "a,", "{fill:red}</style>"),
        ("<style>", "a{fill:red}", "</style>"),
        ("<g style=\"", ";", "\"/>"),
        ("<g style=\"", "fill:url(#a);", "\"/>"),
        ("<g fill=\"", "1 ", "\"/>"),
    ] {
        is_too_much(&drawing(&format!("{before}{}{after}", piece.repeat(1_000_000))));
    }
    // Written anew, a sign can be six letters long.
    is_too_much(&drawing(&format!("<text>{}</text>", "\"".repeat(6_000_000))));
}

/// Finding out which parts a rule is for takes the product of both.
#[test]
fn many_rules_for_many_parts_are_too_much() {
    let rule = |count| format!("<style>{}{{fill:url(#p)}}</style>", vec![".b"; count].join(","));
    is_too_much(&drawing(&format!(
        "{}{}",
        rule(15_000),
        "<g class=\"a\"/>".repeat(90_000)
    )));
    let classes: String = (0..20_000).map(|name| format!("c{name} ")).collect();
    let parts = format!("<g class=\"{classes}\"/>").repeat(20);
    // Only the rules for one of its classes are compared with a part.
    copy(&drawing(&format!("{}{parts}", rule(5_000)))).unwrap();
    // Every rule is for all of them.
    let rules: String = (0..4_000).map(|name| format!("g{{fill:url(#p{name})}}")).collect();
    is_too_much(&drawing(&format!("<style>{rules}</style>{}", "<g/>".repeat(90_000))));
    // A detailed map with the rules of a drawing program.
    let rules: String = (0..100).map(|name| format!(".c{name}{{fill:url(#p{name})}}")).collect();
    copy(&drawing(&format!(
        "<style>{rules}</style>{}",
        "<g class=\"c7\"/>".repeat(20_000)
    )))
    .unwrap();
}

#[test]
fn work_that_takes_too_long_is_stopped() {
    let limits = Limits {
        time: std::time::Duration::ZERO,
        ..Limits::default()
    };
    let file = drawing(&"<g class=\"a\"/>".repeat(20_000));
    assert_eq!(make(file.as_bytes(), &limits), Err(Refused::TooSlow));
}
