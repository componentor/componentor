//! Drawings (SVG): hostile ones are refused with what was found and where, and ordinary ones look the same.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use componentor_pictures::Found::{
    CodeLink, Definitions, DocumentType, EmbeddedFile, EventHandler, External, HugeEffect, Loop, Script, TooDeep,
    TooMuch, WebPage,
};
use componentor_pictures::{CopyKind, Finding, Format, Found, LeftOut, Limits, Made, Refused, make, svg};
use image::DynamicImage;
use resvg::{tiny_skia, usvg};

use crate::support::{Extras, corners, made, png, refused};

fn drawing(inside: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         viewBox=\"0 0 100 100\">\n{inside}\n</svg>"
    )
}

fn copy(made: &Made) -> &str {
    assert_eq!(made.copies.len(), 1);
    assert_eq!(made.copies[0].kind, CopyKind::Drawing);
    std::str::from_utf8(&made.copies[0].bytes).unwrap()
}

/// The copy, also of a drawing that is made into a picture in the end, and what it lost.
fn whole(file: &str) -> (String, Vec<LeftOut>) {
    svg::copy_of(file.as_bytes(), &Limits::default()).unwrap()
}

/// The copy of what is inside a drawing, without the drawing itself.
fn inside(text: &str) -> String {
    let (copy, _) = whole(&drawing(text));
    let (_, inside) = copy.split_once('>').unwrap();
    inside.strip_suffix("</svg>").unwrap_or("").to_owned()
}

fn found(file: &str) -> Vec<(Found, Option<u32>)> {
    match make(file.as_bytes(), &Limits::default()) {
        Err(Refused::Suspicious(findings)) => findings
            .into_iter()
            .map(|Finding { found, line }| (found, line))
            .collect(),
        other => {
            let cost = other.map(|made| svg::cost(copy(&made)));
            panic!("{}\nis {cost:?}", &file[..file.len().min(300)])
        }
    }
}

/// Known attacks, as they are in public collections of them, each on the second line.
#[test]
fn hostile_drawings_are_blocked_with_the_reason_and_the_line() {
    let page = "xmlns=\"http://www.w3.org/1999/xhtml\"";
    for (text, expected) in [
        // Scripts.
        ("<script>alert(1)</script>", Script),
        ("<script type=\"text/ecmascript\"><![CDATA[alert(1)]]></script>", Script),
        ("<script href=\"https://example.com/a.js\"/>", Script),
        ("<g><defs><script xlink:href=\"#a\"/></defs></g>", Script),
        ("<SCRIPT>alert(1)</SCRIPT>", Script),
        (
            "<s:script xmlns:s=\"http://www.w3.org/2000/svg\">alert(1)</s:script>",
            Script,
        ),
        (
            "<h:script xmlns:h=\"http://www.w3.org/1999/xhtml\">alert(1)</h:script>",
            Script,
        ),
        ("<metadata><script>alert(1)</script></metadata>", Script),
        ("<x:a xmlns:x=\"urn:x\"><script>alert(1)</script></x:a>", Script),
        ("<handler type=\"text/javascript\">alert(1)</handler>", Script),
        ("<animate attributeName=\"onload\" values=\"alert(1)\"/>", Script),
        (
            "<a><set attributeName=\"href\" to=\"javascript:alert(1)\"/><text>a</text></a>",
            Script,
        ),
        (
            "<a><animate attributeName=\"xlink:href\" values=\"javascript:alert(1)\"/></a>",
            Script,
        ),
        ("<rect style=\"width:expression(alert(1))\"/>", Script),
        ("<rect style=\"-moz-binding:url(#a)\"/>", Script),
        // Event handlers.
        ("<rect onload=\"alert(1)\"/>", EventHandler),
        ("<rect ONLOAD=\"alert(1)\"/>", EventHandler),
        ("<g><animate onbegin=\"alert(1)\"/></g>", EventHandler),
        ("<image href=\"#a\" onerror=\"alert(1)\"/>", EventHandler),
        ("<unknown onfocusin=\"alert(1)\" tabindex=\"1\"/>", EventHandler),
        // Links that run code.
        ("<a href=\"javascript:alert(1)\"><text>a</text></a>", CodeLink),
        ("<a xlink:href=\"javascript:alert(1)\"><text>a</text></a>", CodeLink),
        (
            "<a href=\" &#x20;JaVa&#10;ScRiPt:alert(1)\"><text>a</text></a>",
            CodeLink,
        ),
        ("<a href=\"java&#x09;script:alert(1)\"><text>a</text></a>", CodeLink),
        ("<a href=\"vbscript:a\"/>", CodeLink),
        ("<a href=\"data:text/html,&lt;script>alert(1)&lt;/script>\"/>", CodeLink),
        ("<use href=\"javascript:alert(1)\"/>", CodeLink),
        ("<rect fill=\"url(javascript:alert(1))\"/>", CodeLink),
        // Web pages.
        ("<foreignObject><p>a</p></foreignObject>", WebPage),
        (
            &format!("<foreignObject><body {page}><img src=\"x\"/></body></foreignObject>"),
            WebPage,
        ),
        ("<switch><foreignObject/><text>a</text></switch>", WebPage),
        (&format!("<h:iframe xmlns:h{}/>", &page[5..]), WebPage),
        (&format!("<g><style {page}>a</style></g>"), WebPage),
        ("<iframe src=\"https://example.com\"/>", WebPage),
        ("<video href=\"#a\"/>", WebPage),
        // Whatever is fetched from another address.
        ("<image href=\"https://example.com/a.png\"/>", External),
        ("<image xlink:href=\"//example.com/a.png\"/>", External),
        ("<image xlink:href=\"file:///etc/passwd\"/>", External),
        ("<image href=\"a.png\"/>", External),
        (
            "<image href=\"#a\" xlink:href=\"https://example.com/a.png\"/>",
            External,
        ),
        ("<use href=\"https://example.com/a.svg#b\"/>", External),
        ("<use href=\"b.svg#c\"/>", External),
        ("<linearGradient xlink:href=\"https://example.com/a.svg#b\"/>", External),
        (
            "<filter><feImage href=\"https://example.com/a.png\"/></filter>",
            External,
        ),
        ("<rect fill=\"url(https://example.com/a.svg#b)\"/>", External),
        ("<rect style=\"fill:url('https://example.com/a.svg#b')\"/>", External),
        ("<rect style=\"fill:u&#92;72l(//example.com/a)\"/>", External),
        ("<rect cursor=\"url(https://example.com/a.cur), auto\"/>", External),
        (
            "<rect style=\"background-image:image-set('https://example.com/a.png' 1x)\"/>",
            External,
        ),
        ("<style>@import 'https://example.com/a.css';</style>", External),
        ("<style>@import url(//example.com/a.css);</style>", External),
        ("<style><![CDATA[@\\69mport \"a.css\";]]></style>", External),
        (
            "<style>@font-face{font-family:a;src:url(https://example.com/a.woff2)}</style>",
            External,
        ),
        (
            "<style>/* */ rect{fill:url( \"https://example.com/a\" )}</style>",
            External,
        ),
        ("<style media=\"print\">rect{fill:url(a.png)}</style>", External),
        (
            "<font-face-uri xlink:href=\"https://example.com/a.svg#font\"/>",
            External,
        ),
        ("<cursor xlink:href=\"https://example.com/a.cur\"/>", External),
        // Files inside the drawing.
        ("<image href=\"data:image/svg+xml;base64,PHN2Zy8+\"/>", EmbeddedFile),
        (
            "<image href=\"data:image/svg+xml,&lt;svg onload='alert(1)'/>\"/>",
            EmbeddedFile,
        ),
        ("<image href=\"data:text/html;base64,PGh0bWw+\"/>", EmbeddedFile),
        ("<use href=\"data:image/svg+xml;base64,PHN2Zy8+#a\"/>", EmbeddedFile),
        // Effects that would take the memory.
        ("<filter><feMorphology radius=\"100000\"/></filter>", HugeEffect),
        ("<filter><feTurbulence numOctaves=\"1000000\"/></filter>", HugeEffect),
        ("<filter width=\"99999999\"/>", HugeEffect),
        ("<pattern width=\"0.0000001\" height=\"1\"/>", HugeEffect),
    ] {
        assert_eq!(found(&drawing(text)), [(expected, Some(2))], "{text}");
    }
}

/// They are only known when everything has been read, so nobody hears on which line they are.
#[test]
fn parts_that_contain_themselves_are_blocked() {
    for part in [
        "<g id=\"a\"><use href=\"#a\"/></g>",
        "<symbol id=\"a\"><g><use href=\"#a\"/></g></symbol><use href=\"#a\"/>",
    ] {
        assert_eq!(found(&drawing(part)), [(Loop, None)], "{part}");
    }
    let gradients =
        "<linearGradient id=\"a\" href=\"#b\"/><linearGradient id=\"b\" href=\"#a\"/><rect fill=\"url(#a)\"/>";
    assert_eq!(found(&drawing(gradients)), [(TooMuch, None)]);
    // Nobody sees this one, so it isn't in the copy.
    assert_eq!(inside("<pattern id=\"a\"><rect fill=\"url(#a)\"/></pattern>"), "");
}

#[test]
fn document_types_and_what_the_browser_fetches_first_are_blocked() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><text>&a;</text></svg>";
    for (start, expected) in [
        ("<!DOCTYPE svg [<!ENTITY a \"b\">]>", Definitions),
        (
            "<!DOCTYPE svg [<!ENTITY a SYSTEM \"file:///etc/passwd\">]>",
            Definitions,
        ),
        (
            "<!DOCTYPE svg [<!ENTITY % a SYSTEM \"https://example.com/a\"> %a;]>",
            Definitions,
        ),
        ("<!DOCTYPE svg [<!ATTLIST svg onload CDATA \"alert(1)\">]>", Definitions),
        // Ten lines like this one make billions.
        (
            "<!DOCTYPE svg [<!ENTITY a \"bbbb\"><!ENTITY c \"&a;&a;&a;&a;\">]>",
            Definitions,
        ),
        // As old versions of Illustrator write it.
        (
            "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.0//EN\" \"http://www.w3.org/TR/2001/REC-SVG-20010904/DTD/svg10.dtd\" [<!ENTITY ns_svg \"http://www.w3.org/2000/svg\">]>",
            Definitions,
        ),
        ("<!doctype svg SYSTEM \"https://example.com/a.dtd\">", DocumentType),
        ("<!DOCTYPE svg><!DOCTYPE svg [<!ENTITY a \"b\">]>", DocumentType),
        ("<!DOCTYPE svg><!DOCTYPE svg>", DocumentType),
        ("<?xml-stylesheet href=\"https://example.com/a.css\"?>", External),
    ] {
        let file = format!("<?xml version=\"1.0\"?>\n<!-- a -->\n{start}\n{svg}");
        assert_eq!(found(&file), [(expected, Some(3))], "{start}");
    }
}

/// Many programs write one that only names the standard. It isn't in the copy, and nobody asks its address.
#[test]
fn a_document_type_that_defines_nothing_is_left_out() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0h9v9z\"/></svg>";
    let plain = make(svg.as_bytes(), &Limits::default()).unwrap();
    for start in [
        "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\"\n \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">",
        "<!DOCTYPE svg SYSTEM 'https://example.com/<!ENTITY'>",
        "<!DOCTYPE svg []>",
        // Not one at all: it's in a comment.
        "<!--> <!DOCTYPE svg [<!ENTITY a 'b'>]> -->",
    ] {
        let file = format!("<?xml version=\"1.0\"?>\n{start}\n{svg}");
        let wide: Vec<u8> = [0xfeff]
            .into_iter()
            .chain(file.encode_utf16())
            .flat_map(u16::to_be_bytes)
            .collect();
        for file in [file.as_bytes(), &[b"\xef\xbb\xbf", file.as_bytes()].concat(), &wide] {
            assert_eq!(make(file, &Limits::default()).unwrap(), plain, "{start}");
        }
    }
    // What comes after it is still looked at, and is on the line where it was.
    let hostile = "<!DOCTYPE svg SYSTEM\n'a'>\n<svg xmlns=\"http://www.w3.org/2000/svg\">\n<script/></svg>";
    assert_eq!(found(hostile), [(Script, Some(4))]);
}

#[test]
fn a_document_type_in_the_wrong_place_is_blocked_or_broken() {
    let namespace = "xmlns=\"http://www.w3.org/2000/svg\"";
    for file in [
        format!("<svg {namespace}><!DOCTYPE svg></svg>"),
        format!("<svg {namespace}/><!DOCTYPE svg [<!ENTITY a 'b'>]>"),
    ] {
        assert_eq!(found(&file), [(DocumentType, Some(1))], "{file}");
    }
    for file in [
        // An entity that nothing defines, as when a program adds one from the address.
        format!("<!DOCTYPE svg SYSTEM 'a.dtd'><svg {namespace}><text>&a;</text></svg>"),
        format!("<!DOCTYPE svg SYSTEM 'a.dtd'><svg {namespace}><text>%a;</text>]></svg>&a;"),
        format!("<![CDATA[<!DOCTYPE svg>]]><svg {namespace}/>"),
    ] {
        assert!(make(file.as_bytes(), &Limits::default()).is_err(), "{file}");
    }
}

/// The same attacks in other kinds of text.
#[test]
fn text_in_other_codes_is_read_as_a_browser_does() {
    let hostile = drawing("<script>alert(1)</script>");
    let wide = |start: [u8; 2], write: fn(u16) -> [u8; 2]| {
        let text = hostile.encode_utf16().flat_map(write);
        start.into_iter().chain(text).collect::<Vec<u8>>()
    };
    let marked = [b"\xef\xbb\xbf", hostile.as_bytes()].concat();
    for file in [
        wide([0xff, 0xfe], u16::to_le_bytes),
        wide([0xfe, 0xff], u16::to_be_bytes),
        marked,
    ] {
        let expected = Finding {
            found: Script,
            line: Some(2),
        };
        assert_eq!(refused(&file), Refused::Suspicious(vec![expected]));
    }
    // A code that says it's something else, where `+ADw-` is `<`. The copy is UTF-8, so it's only text.
    let hidden = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-7\"?>{}",
        drawing("<text>+ADw-script+AD4-</text>")
    );
    let (copy, _) = whole(&hidden);
    assert!(copy.contains("<text>+ADw-script+AD4-</text>"));
    assert!(!copy.contains("UTF-7"));
    let latin = [drawing("<text>").as_bytes(), b"\xe6"].concat();
    assert_eq!(refused(&latin), Refused::Damaged(Format::Svg));
}

#[test]
fn everything_that_was_found_is_said_in_order() {
    let file = drawing(
        "<rect onclick=\"a()\"/>\n<image href=\"https://example.com/a.png\"/>\n\n<script/><g onload=\"a()\" \
         style=\"fill:url(b.svg)\"/>",
    );
    assert_eq!(
        found(&file),
        [
            (EventHandler, Some(2)),
            (External, Some(3)),
            (Script, Some(5)),
            (EventHandler, Some(5)),
            (External, Some(5)),
        ]
    );
    assert_eq!(found(&drawing(&"<script/>".repeat(1_000))).len(), 20);
}

#[test]
fn drawings_that_unfold_into_too_much_are_blocked() {
    // Each part shows the one before it ten times: a billion squares from a kilobyte.
    let ten = |tag: &dyn Fn(usize) -> String| (1..10).map(tag).collect::<String>();
    let shown = |step: usize, how: &str| format!("<g id=\"a{step}\">{}</g>", how.repeat(10));
    let uses = ten(&|step| shown(step, &format!("<use href=\"#a{}\"/>", step - 1)));
    let uses = format!("<defs><rect id=\"a0\"/>{uses}</defs><use href=\"#a9\"/>");
    assert_eq!(found(&drawing(&uses)), [(TooMuch, None)]);

    // The same with patterns, with styles, and with names in code.
    let pattern = |step: usize, part: &str| format!("<pattern id=\"a{step}\">{}</pattern>", part.repeat(10));
    for (sheet, part) in [
        ("", "<rect fill=\"url(#a@)\"/>"),
        ("", "<rect style=\"fill:url(#%61@)\"/>"),
        ("", "<g stroke=\"url('#a@')\"><path/></g>"),
        ("<style>.c@{fill:url(#a@)}</style>", "<rect class=\"b c@\"/>"),
        (
            "<style>pattern > .c@, #b{fill:url(#a@)}</style>",
            "<rect class=\"c@\"/>",
        ),
    ] {
        let part = |step: usize| part.replace('@', &(step - 1).to_string());
        let sheets = ten(&|step| sheet.replace('@', &(step - 1).to_string()));
        let patterns = ten(&|step| pattern(step, &part(step)));
        let file = format!("{sheets}<rect id=\"a0\"/>{patterns}<rect fill=\"url(#a9)\"/>");
        assert_eq!(found(&drawing(&file)), [(TooMuch, None)], "{}", part(1));
    }

    // A thousand marks on each of a thousand points.
    let marker = format!("<marker id=\"m\">{}</marker>", "<path/>".repeat(1_000));
    let line = "1 2 ".repeat(1_000);
    let file = format!("{marker}<g marker-mid=\"url(#m)\"><polyline points=\"{line}\"/></g>");
    assert_eq!(found(&drawing(&file)), [(TooMuch, None)]);

    // Effects are counted by how much they do.
    let effect = format!("<filter id=\"f\">{}</filter>", "<feGaussianBlur/>".repeat(200));
    let file = format!("{effect}{}", "<rect filter=\"url(#f)\"/>".repeat(200));
    assert_eq!(found(&drawing(&file)), [(TooMuch, None)]);
}

/// Masks in masks, paints in paints and so on, each of which shows the one before it five times. `how` is how a part
/// asks for the one with the number `@`.
fn nested(element: &str, how: &str) -> String {
    let step = |at: usize| {
        let part = format!("<path d=\"M0 0 5 9 9 0\" {}/>", how.replace('@', &at.to_string()));
        format!("<{element} id=\"a{}\">{}</{element}>", at + 1, part.repeat(5))
    };
    let steps: String = (0..12).map(step).collect();
    format!(
        "<{element} id=\"a0\"><path/></{element}>{steps}<path d=\"M0 0 5 9 9 0\" {}/>",
        how.replace('@', "12")
    )
}

const REFERENCES: [(&str, &str); 7] = [
    ("pattern", "fill"),
    ("pattern", "stroke"),
    ("mask", "mask"),
    ("clipPath", "clip-path"),
    ("marker", "marker-start"),
    ("marker", "marker-mid"),
    ("marker", "marker-end"),
];

#[test]
fn whatever_is_shown_again_counts_wherever_it_is_asked_for() {
    for (element, property) in REFERENCES {
        for how in [
            format!("{property}=\"url(#a@)\""),
            format!("style=\"{property}:url(#a@)\""),
        ] {
            assert_eq!(found(&drawing(&nested(element, &how))), [(TooMuch, None)], "{how}");
        }
    }
}

/// Words that take the value of another element aren't in a copy: nothing says the same, or a value does.
#[test]
fn no_copy_takes_a_reference_from_another_element() {
    let words = [
        "inherit",
        "INHERIT",
        "inh\\65rit",
        "unset",
        "initial",
        "revert",
        "revert-layer",
        "new-word",
    ];
    let others = REFERENCES.iter().map(|(_, property)| *property);
    for property in others.chain(["filter", "marker", "background", "clip", "shape-inside"]) {
        for word in words {
            for part in [
                format!("<g {property}=\"url(#a)\"><path {property}=\"{word}\"/></g>"),
                format!("<g {property}=\"url(#a)\"><path style=\"{property}:{word}\"/></g>"),
                format!("<g {property}=\"url(#a)\"><path style=\"{property}:{word}!important\"/></g>"),
                format!("<g {property}=\"url(#a)\"><path style=\"{property}:var(--a,{word})\"/></g>"),
                format!("<style>path{{{property}:{word}}}</style><g {property}=\"url(#a)\"><path/></g>"),
            ] {
                let copy = whole(&drawing(&part)).0.to_ascii_lowercase();
                assert!(
                    !copy.contains(&format!("{property}:{word}").to_ascii_lowercase()),
                    "{copy}"
                );
                assert!(
                    !copy.contains("inherit") && !copy.contains("unset") && !copy.contains("revert"),
                    "{copy}"
                );
            }
        }
    }
    // Saying nothing is only the same for what is handed down anyway.
    let part = |property: &str| {
        let part = format!("<g {property}=\"url(#a)\"><rect {property}=\"inherit\"/></g>");
        whole(&drawing(&part)).1
    };
    assert_eq!(part("fill"), []);
    assert_eq!(part("mask"), [LeftOut::Styles]);
}

/// Each of these was accepted by an earlier version, and kept a browser busy for longer than half a minute.
#[test]
fn drawings_that_got_past_earlier_versions_are_too_much() {
    let row = |count: u32, part: &dyn Fn(u32) -> String| (0..count).map(part).collect::<String>();
    // Every step of the effect works twice on the one before it.
    let effect = |step: &dyn Fn(u32) -> String| {
        let steps = row(24, step);
        format!(
            "<filter id=\"f\"><feGaussianBlur result=\"r0\"/>{steps}</filter>\
             <rect width=\"99\" height=\"99\" filter=\"url(#f)\"/>"
        )
    };
    let twice = effect(&|at| format!("<feBlend in=\"r{at}\" in2=\"r{at}\" result=\"r{}\"/>", at + 1));
    let merged = effect(&|at| {
        let input = format!("<feMergeNode in=\"r{at}\"/>");
        format!("<feMerge result=\"r{}\">{input}{input}</feMerge>", at + 1)
    });
    // Browsers don't read `marker` as an attribute, so the line has the arrowheads of what is around it.
    let circles = "<circle r=\"300\" opacity=\".5\"/>".repeat(20);
    let points = row(1_000, &|at| format!("L{} {at}", at * 37 % 900));
    let marked = format!(
        "<g marker-mid=\"url(#m)\"><path marker=\"none\" d=\"M0 0{points}\"/></g><marker id=\"m\">{circles}</marker>"
    );
    // Dashes that a browser doesn't understand, so the small ones count.
    let lines = row(500, &|at| {
        format!("<path d=\"M0 {at}H900\" stroke-dasharray=\"1000000 -5\"/>")
    });
    let dashed = format!("<g stroke=\"red\" stroke-dasharray=\".02\">{lines}</g>");
    // Curves that swing further out each time.
    let curves = row(6_000, &|at| format!("T{} {}", f64::from(at) * 0.15, at % 2));
    let swinging = format!("<path d=\"M0 0Q5 1 1 0{curves}\"/>");
    // Next to each other, but each as wide as the whole drawing.
    let steps = row(20_000, &|at| format!("L{0} {0}", f64::from(at) * 0.045));
    let wide = format!("<path fill=\"none\" stroke=\"red\" stroke-width=\"800\" d=\"M0 0{steps}\"/>");
    // Letters that are 20% larger 30 times, with a dash at each pixel.
    let larger = format!(
        "<text stroke=\"red\" stroke-dasharray=\"1\">{}Large{}</text>",
        "<tspan font-size=\"larger\">".repeat(30),
        "</tspan>".repeat(30)
    );
    for part in [twice, merged, marked, dashed, swinging, wide, larger] {
        assert_eq!(found(&drawing(&part)), [(TooMuch, None)], "{}", &part[..90]);
    }
}

#[test]
fn drawings_that_are_too_deep_or_too_many_are_blocked_before_they_are_read() {
    let deep = format!("{}{}", "<g>".repeat(100_000), "</g>".repeat(100_000));
    assert_eq!(found(&drawing(&deep)), [(TooDeep, Some(2))]);
    assert_eq!(found(&drawing(&"<g/>".repeat(100_001))), [(TooMuch, Some(2))]);
    let attributes: String = (0..60_000).map(|at| format!(" a{at}=\"\"")).collect();
    assert_eq!(found(&drawing(&format!("<g{attributes}/>"))), [(TooMuch, Some(2))]);
    // A row of parts that each show the next.
    let row: String = (0..5_000)
        .map(|at| format!("<g id=\"a{at}\"><use href=\"#a{}\"/></g>", at + 1))
        .collect();
    assert_eq!(found(&drawing(&row))[0].0, TooDeep);
}

#[test]
fn what_is_harmless_and_unknown_is_left_out() {
    for (text, kept) in [
        ("<rect data-name=\"a\" x=\"1\"/>", "<rect x=\"1\"/>"),
        ("<x:y xmlns:x=\"urn:x\" x:z=\"1\"><g/></x:y>", ""),
        ("<!-- a --><?a b?><g/>", "<g/>"),
        ("<title>a</title><desc>b</desc><metadata>c</metadata>", ""),
        ("<g id=\"Ann's layer\"/>", "<g/>"),
        ("<g class=\"a b\">loose text</g>", "<g/>"),
        (
            "<rect style=\"cursor:pointer;fill:red;-x-y:z\"/>",
            "<rect fill=\"red\"/>",
        ),
        ("<rect width=\"&lt;1\" x=\"a:b\"/>", "<rect/>"),
        (
            "<text x=\"1\">1 &lt; 2 &amp;&#38; 3</text>",
            "<text x=\"1\">1 &lt; 2 &amp;&amp; 3</text>",
        ),
        ("<text font-family=\"a;b\">c</text>", "<text>c</text>"),
        (
            "<use xlink:href=\"#a%20b\"/><g id=\"a b\"/>",
            "<use href=\"#a0\"/><g id=\"a0\"/>",
        ),
        // The rules of a style sheet are written into the parts that they are for.
        (
            "<style>/*]]&gt;*/g&gt;rect{fill:red}.a{fill:blue}</style><g><rect/><rect class=\"a\"/></g><rect/>",
            "<g><rect fill=\"red\"/><rect fill=\"blue\"/></g><rect/>",
        ),
    ] {
        assert_eq!(inside(text), kept, "{text}");
    }
}

#[test]
fn what_can_change_the_look_is_said() {
    for (text, left_out, kept) in [
        (
            "<g><animate attributeName=\"x\" to=\"1\"/></g>",
            LeftOut::Motion,
            "<g/>",
        ),
        ("<rect style=\"animation:a 1s\"/>", LeftOut::Motion, "<rect/>"),
        (
            "<a href=\"https://example.com\" fill=\"red\"><path d=\"M0 0\"/></a>",
            LeftOut::Links,
            "<g fill=\"red\"><path d=\"M0 0\"/></g>",
        ),
        (
            "<text>a<a href=\"https://example.com\">b</a></text>",
            LeftOut::Links,
            "<text>a<tspan>b</tspan></text>",
        ),
        (
            "<style>@font-face{src:url(data:font/woff2;base64,AA)}</style>",
            LeftOut::Fonts,
            "",
        ),
        (
            "<style>@media (prefers-color-scheme:dark){a{fill:red}}</style>",
            LeftOut::Styles,
            "",
        ),
        (
            "<rect style=\"--a:red\" fill=\"var(--a)\"/>",
            LeftOut::Styles,
            "<rect/>",
        ),
        ("<flowRoot><flowPara>a</flowPara></flowRoot>", LeftOut::Parts, ""),
    ] {
        assert_eq!(whole(&drawing(text)).1, [left_out], "{text}");
        assert_eq!(inside(text), kept, "{text}");
    }
    // Without a page around it, nothing sets this color, and a browser shows it the same way.
    for text in ["<title>a</title>", "<rect fill=\"var(--a)\"/>"] {
        assert_eq!(made(drawing(text).as_bytes()).left_out, [], "{text}");
    }
}

/// Made into pixels by a program that knows nothing of our lists. It draws no text, because that depends on the fonts
/// of the computer.
fn seen(svg: &str) -> tiny_skia::Pixmap {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();
    let mut pixels = tiny_skia::Pixmap::new(400, 300).unwrap();
    let scale = tiny_skia::Transform::from_scale(400.0 / tree.size().width(), 300.0 / tree.size().height());
    resvg::render(&tree, scale, &mut pixels.as_mut());
    pixels
}

#[test]
fn drawings_from_common_programs_look_the_same_and_lose_their_notes() {
    let picture = STANDARD.encode(png(&DynamicImage::ImageRgb8(corners(16, 16)), Extras::default()));
    let figma = include_str!("../drawings/figma.svg").replace("PICTURE", &picture);
    // The browser of whoever sends it makes this one into a picture.
    assert_eq!(found(&figma), [(TooMuch, None)]);
    for (file, secrets) in [
        (
            include_str!("../drawings/inkscape.svg"),
            &["Ann", "Lag 1", "inkscape", "sodipodi", "license"][..],
        ),
        (include_str!("../drawings/illustrator.svg"), &["Adobe", "Layer_1"]),
    ] {
        let (copy, left_out) = whole(file);
        assert_eq!(left_out, []);
        for secret in secrets {
            assert!(file.contains(secret) && !copy.contains(secret), "{secret} in {copy}");
        }
        let (before, after) = (seen(file), seen(&copy));
        let blank = before.data().iter().filter(|byte| **byte == 0).count();
        assert!(blank < before.data().len() * 9 / 10, "there is something to compare");
        let most = before
            .data()
            .iter()
            .zip(after.data())
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        assert!(most <= Some(3), "{most:?} {copy}");
        // A copy has nothing left to take away.
        assert_eq!(copy, whole(&copy).0);
    }
}

/// Browsers need any time for these, and each in another way. The browser of the person who sends one makes it into a
/// picture instead.
#[test]
fn what_browsers_can_need_any_time_for_is_too_much() {
    let png = "<image href=\"data:image/png;base64,iVBORw0KGgo=\"/>";
    let refer = |element: &str, property: &str| {
        format!("<{element} id=\"a\"><path/></{element}><path {property}=\"url(#a)\"/>")
    };
    for part in [
        "<text>a</text>".to_owned(),
        "<path id=\"a\"/><text><textPath href=\"#a\">a</textPath></text>".to_owned(),
        png.to_owned(),
        refer("filter", "filter"),
        refer("mask", "mask"),
        refer("pattern", "fill"),
        refer("pattern", "stroke"),
        refer("marker", "marker-mid"),
        "<g style=\"filter:blur(1px)\"/>".to_owned(),
        "<g style=\"mix-blend-mode:multiply\"/>".to_owned(),
        "<g style=\"isolation:isolate\"/>".to_owned(),
        // Something that is cut out with what is cut out itself, or with more than shapes.
        "<clipPath id=\"b\"><path/></clipPath><clipPath id=\"a\" clip-path=\"url(#b)\"><path/></clipPath>\
         <path clip-path=\"url(#a)\"/>"
            .to_owned(),
        "<clipPath id=\"a\"><text>a</text></clipPath><path clip-path=\"url(#a)\"/>".to_owned(),
        // More sheets on top of each other than a small computer has memory for.
        format!("{}{}", "<g opacity=\".9\">".repeat(9), "</g>".repeat(9)),
        format!(
            "<linearGradient id=\"a\">{}</linearGradient><path fill=\"url(#a)\"/>",
            "<stop/>".repeat(65)
        ),
    ] {
        assert_eq!(found(&drawing(&part)), [(TooMuch, None)], "{part}");
    }
    // What nobody sees isn't in the copy, and one that says nothing changes nothing.
    for part in [
        &format!("<defs>{png}<filter id=\"a\"><feGaussianBlur/></filter></defs><path/>"),
        "<path filter=\"none\" mask=\"none\" style=\"mix-blend-mode:normal\"/>",
    ] {
        made(drawing(part).as_bytes());
    }
}

/// Found by reviewers. Each was small to an earlier version and kept a browser busy for 15 seconds to minutes.
#[test]
fn drawings_that_were_light_to_us_and_heavy_to_browsers() {
    let row = |count: u32, part: &dyn Fn(u32) -> String| (0..count).map(part).collect::<String>();
    let curves = row(5_000, &|at| format!("c{0} 9 9 {0} 1 1", at % 9));
    let texts = format!(
        "<path id=\"a\" d=\"M0 0{curves}\"/>{}",
        "<text><textPath href=\"#a\">a</textPath></text>".repeat(1_000)
    );
    let stops = row(12_000, &|at| format!("<stop offset=\"{}\"/>", f64::from(at) / 12_000.0));
    let colors = format!(
        "<linearGradient id=\"a\">{stops}</linearGradient>{}",
        "<rect width=\"9\" height=\"9\" fill=\"url(#a)\"/>".repeat(1_000)
    );
    let emoji = "<text font-size=\"900\">\u{1f600}</text>".repeat(700);
    let kernel = "1 ".repeat(49);
    let effect = format!(
        "<filter id=\"a\"><feConvolveMatrix order=\"7\" kernelMatrix=\"{kernel}\"/></filter>\
         <rect width=\"100\" height=\"100\" filter=\"url(#a)\"/>"
    );
    // Pieces without a length, each shown as a dot nearly as wide as the drawing.
    let wide = "fill=\"none\" stroke=\"red\" stroke-width";
    let dots = format!(
        "<path {wide}=\"70\" stroke-linecap=\"round\" d=\"{}\"/>",
        row(10_000, &|at| format!("M{} {}z", at * 37 % 100, at * 61 % 100))
    );
    let dashes = format!("<path {wide}=\"140\" stroke-dasharray=\".00625 .00625\" d=\"M0 50C30 49 60 51 100 50\"/>");
    let nested = format!(
        "{}<rect width=\"100\" height=\"100\"/>{}",
        "<svg width=\"100\" height=\"100\"><g transform=\"rotate(3 50 50)\">".repeat(25),
        "</g></svg>".repeat(25)
    );
    let shown = "<symbol id=\"a\"><path d=\"M0 0H100V100Z\"/></symbol><g transform=\"matrix(.9 .1 -.1 .9 0 0)\">"
        .to_owned()
        + &"<use href=\"#a\" width=\"100\" height=\"100\"/>".repeat(250)
        + "</g>";
    // Curves that go on far outside of what is seen.
    let far = row(150, &|at| {
        let [x, y] = [at * 37 % 100, at * 61 % 100];
        format!("C{x} {y} {y} {x} {y} 0")
    });
    let far = format!("<path fill=\"none\" stroke=\"red\" transform=\"scale(700000)\" d=\"M0 0{far}\"/>");
    for part in [
        texts,
        colors,
        emoji,
        effect,
        dots,
        dashes,
        nested.repeat(250),
        nested,
        shown,
        far,
    ] {
        assert_eq!(found(&drawing(&part)), [(TooMuch, None)], "{}", &part[..60]);
    }
}

/// A little under each limit it stays a drawing, and a little over it doesn't, however it's written.
#[test]
fn each_cost_has_a_limit() {
    let row = |count: u32, part: &dyn Fn(u32) -> String| (0..count).map(part).collect::<String>();
    let square = "<rect width=\"100\" height=\"100\"";
    let gradient = |stops: usize| format!("<linearGradient id=\"g\">{}</linearGradient>", "<stop/>".repeat(stops));
    let far = |lines: u32| {
        let lines = row(lines, &|at| format!("L{} {}", at * 37 % 100, at * 61 % 100));
        format!("<path d=\"M0 0{lines}\"/>")
    };
    // How a drawing with so many of something is written.
    type Written<'a> = &'a dyn Fn(u32) -> String;
    let all: [(&str, u32, Written); 18] = [
        // Two that no real drawing is refused for: a map of dots, and lines with ordinary dashes.
        ("small dots", 40_000, &|count| {
            let dots = row(count, &|at| format!("M{} {}z", at * 37 % 100, at * 61 % 100));
            format!("<path fill=\"none\" stroke=\"red\" stroke-width=\".1\" stroke-linecap=\"round\" d=\"{dots}\"/>")
        }),
        ("lines with ordinary dashes", 100, &|count| {
            let lines = row(count, &|at| format!("<path d=\"M0 {}H100\"/>", at % 100));
            format!("<g stroke=\"red\" stroke-width=\".2\" stroke-dasharray=\".6 .4\">{lines}</g>")
        }),
        ("parts that are cut off at turned sides", 10, &|count| {
            let part = "<svg width=\"100\" height=\"100\"><path d=\"M0 0h9v9z\"/></svg>";
            format!("<g transform=\"rotate(9)\">{}</g>", part.repeat(count as usize))
        }),
        ("parts", 35_000, &|count| row(count, &|_| "<g/>".to_owned())),
        ("parts that are shown again", 15_000, &|count| {
            format!(
                "<path id=\"a\" d=\"M0 0\"/>{}",
                row(count, &|_| "<use href=\"#a\"/>".to_owned())
            )
        }),
        ("points", 150_000, &|count| {
            format!("<path d=\"M0 0{}\"/>", row(count, &|at| format!("h.0{}", at % 9)))
        }),
        ("edges next to each other", 7_000, &|count| {
            row(count, &|at| format!("<path d=\"M{at} 0V20\"/>"))
        }),
        ("edges across each other", 500, &far),
        ("layers", 45, &|count| row(count, &|_| format!("{square}/>"))),
        ("layers of a larger part", 45, &|count| {
            let small = row(count, &|_| "<rect width=\"1\" height=\"1\"/>".to_owned());
            format!("<g transform=\"scale(100)\">{small}</g>")
        }),
        ("wide lines", 40, &|count| {
            row(count, &|_| {
                "<path stroke=\"red\" stroke-width=\"200\" d=\"M0 50H100\"/>".to_owned()
            })
        }),
        ("lines that are as wide everywhere", 40, &|count| {
            let line = "<path vector-effect=\"non-scaling-stroke\" stroke=\"red\" stroke-width=\"200\" d=\"M0 0H1\"/>";
            row(count, &|_| line.to_owned())
        }),
        ("gradients", 11, &|count| {
            gradient(2) + &row(count, &|_| format!("{square} fill=\"url(#g)\"/>"))
        }),
        ("gradients from around it", 11, &|count| {
            format!(
                "{}<g fill=\"url(#g)\">{}</g>",
                gradient(2),
                row(count, &|_| format!("{square}/>"))
            )
        }),
        ("colors of small gradients", 25, &|count| {
            gradient(60) + &row(count, &|_| "<path fill=\"url(#g)\" d=\"M0 0h1v1z\"/>".to_owned())
        }),
        ("see-through parts", 10, &|count| {
            row(count, &|_| "<g opacity=\".5\"/>".to_owned())
        }),
        ("parts that are cut out", 10, &|count| {
            let clip = "<clipPath id=\"a\"><circle r=\"9\"/></clipPath>";
            clip.to_owned() + &row(count, &|_| "<g clip-path=\"url(#a)\"/>".to_owned())
        }),
        ("dashes", 350, &|count| {
            let lines = row(count, &|_| "<path d=\"M0 0H1\" pathLength=\"100\"/>".to_owned());
            format!("<g stroke=\"red\" stroke-dasharray=\"1 1\">{lines}</g>")
        }),
    ];
    for (what, fits, written) in all {
        let result = make(drawing(&written(fits)).as_bytes(), &Limits::default());
        assert!(
            result.is_ok(),
            "{what}: {:?}",
            svg::cost(&whole(&drawing(&written(fits))).0)
        );
        assert_eq!(found(&drawing(&written(fits * 3)))[0].0, TooMuch, "{what}");
    }
    // Dots without ends show nothing, and sides that aren't turned or aren't cut off cost nothing.
    for part in [
        &format!(
            "<path stroke=\"red\" stroke-width=\"70\" d=\"{}\"/>",
            "M9 9z".repeat(10_000)
        ),
        &"<svg width=\"100\" height=\"100\"/>".repeat(1_000),
        &format!(
            "<g transform=\"rotate(9)\">{}</g>",
            "<svg overflow=\"visible\"/>".repeat(1_000)
        ),
    ] {
        made(drawing(part).as_bytes());
    }
    // Half of two things is one whole, and more of two things is too much.
    let both = |parts: u32, layers: u32| all[3].2(parts) + &all[8].2(layers);
    made(drawing(&both(16_000, 20)).as_bytes());
    assert_eq!(found(&drawing(&both(24_000, 30))), [(TooMuch, None)]);
}

#[test]
fn every_copy_can_be_fitted_into_its_place() {
    let space = "xmlns=\"http://www.w3.org/2000/svg\"";
    for (attributes, size, start) in [
        (
            "viewBox=\"0 0 24 12\"",
            (24, 12),
            "width=\"24\" height=\"12\" viewBox=\"0 0 24 12\"",
        ),
        (
            "width=\"48\" viewBox=\"0 0 24 12\"",
            (48, 24),
            "width=\"48\" height=\"24\" viewBox=\"0 0 24 12\"",
        ),
        (
            "width=\"100%\" height=\"100%\" viewBox=\"-5,-5 24 12\"",
            (24, 12),
            "width=\"24\" height=\"12\" viewBox=\"-5 -5 24 12\"",
        ),
        (
            "width=\"40\" height=\"30px\"",
            (40, 30),
            "width=\"40\" height=\"30\" viewBox=\"0 0 40 30\"",
        ),
        ("", (300, 150), "width=\"300\" height=\"150\" viewBox=\"0 0 300 150\""),
        (
            "width=\"1in\" height=\"NaN\" viewBox=\"0 0 0 0\"",
            (96, 150),
            "width=\"96\" height=\"150\" viewBox=\"0 0 96 150\"",
        ),
    ] {
        let made = made(format!("<svg {space} {attributes}/>").as_bytes());
        assert_eq!((made.width, made.height), size, "{attributes}");
        assert_eq!(copy(&made), format!("<svg {space} {start}/>"));
    }
    // Without the name of the format no browser would show it, so the copy has it.
    assert!(copy(&made(b"<svg><rect/></svg>")).starts_with(&format!("<svg {space}")));
}

#[test]
fn text_that_is_not_a_whole_drawing_is_refused() {
    let file = drawing("<g/>");
    assert_eq!(
        refused(&file.as_bytes()[..file.len() - 3]),
        Refused::Damaged(Format::Svg)
    );
    let svg = Refused::CutOff(Format::Svg);
    assert_eq!(refused(&file.as_bytes()[..file.len() - 6]), svg);
    for broken in ["<svg><g></svg>", "<svg a=\"1\" a=\"2\"/>", "<svg>&a;</svg>", "<a:svg/>"] {
        assert_eq!(refused(broken.as_bytes()), Refused::Damaged(Format::Svg), "{broken}");
    }
}

#[test]
fn a_drawing_is_sent_with_headers_that_forbid_scripts() {
    let header = |name: &str| svg::HEADERS.iter().find(|(its, _)| *its == name).unwrap().1;
    let policy = header("Content-Security-Policy");
    assert!(policy.contains("default-src 'none'"));
    // Without `allow-scripts` after it, no script runs, whatever else is said.
    assert!(policy.ends_with("; sandbox"));
    assert!(!policy.contains("script"));
    assert_eq!(header("X-Content-Type-Options"), "nosniff");
}

/// Found in the files of a real program: one odd name among the classes took all of them away, and their colors.
#[test]
fn an_odd_class_name_keeps_the_others() {
    let svg = drawing("<style>.sum{fill:red}</style><path class=\"sum (group by)\" d=\"M0 0h9v9z\"/>");
    let made = make(svg.as_bytes(), &Limits::default()).unwrap();
    assert!(copy(&made).contains("fill=\"red\""), "{}", copy(&made));
    assert!(made.left_out.is_empty());
}
