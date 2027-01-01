use super::*;

const REACHES: &[(&str, &str)] = &[
    ("+ p { top: 0 }", "beside the element"),
    ("~ * { top: 0 }", "beside the element"),
    ("& + p { top: 0 }", "beside the element"),
    ("a, & ~ p { top: 0 }", "beside the element"),
    ("&:hover ~ p { top: 0 }", "beside the element"),
    ("& a & + p { top: 0 }", "beside the element"),
    ("&:hover { + p { top: 0 } }", "beside the element"),
    ("&:hover, a { & + p { top: 0 } }", "beside the element"),
    (
        "@media all { &.a { @media all { ~ p { top: 0 } } } }",
        "beside the element",
    ),
    ("&/**/+/**/p { top: 0 }", "beside the element"),
    ("& || p { top: 0 }", "beside the element"),
    (":not(&) { display: none }", "begin this with `&`"),
    ("body:has(&) { display: none }", "begin this with `&`"),
    (":is(&, body) { display: none }", "begin this with `&`"),
    ("a:not(&) { display: none }", "begin this with `&`"),
    ("} body { display: none", "closes nothing"),
    ("a { } } body { display: none }", "closes nothing"),
    ("@layer base { a { top: 0 } }", "the CSS of the page"),
    ("@scope (body) { a { top: 0 } }", "the CSS of the page"),
    ("@property --x { syntax: \"*\" }", "the CSS of the page"),
    ("a { @keyframes up { to { top: 0 } } }", "Move it out"),
    ("position: fixed", "`position` of one element"),
    ("POSITION: Fixed !important", "`position` of one element"),
    ("p\\6fsition: fixed", "`position` of one element"),
    ("position: var(--x)", "`position` of one element"),
    ("&::before { position: fixed }", "`position` of one element"),
    ("@keyframes a { to { position: fixed } }", "`position` of one element"),
];

const ASKS: &[(&str, &str)] = &[
    ("@import \"https://evil.example/a.css\";", "`@import`"),
    ("@IMPORT url(a.css);", "`@import`"),
    ("@\\69mport url(a.css);", "`@import`"),
    ("@charset \"utf-8\";", "isn't needed"),
    ("@font-face { font-family: a; src: url(a.woff2) }", "under Fonts"),
    (".a { background: url(https://evil.example/a.png) }", "other websites"),
    (".a { background: url(\"//evil.example/a.png\") }", "other websites"),
    (
        ".a { background: \\75rl(\"https://evil.example/a.png\") }",
        "other websites",
    ),
    (
        ".a { background: u\\72l(\"https://evil.example/a.png\") }",
        "other websites",
    ),
    (
        ".a { background: url(\"\\68ttps://evil.example/a.png\") }",
        "other websites",
    ),
    (
        ".a { background: URL(  'https://evil.example/a.png'  ) }",
        "other websites",
    ),
    (".a { --x: url(https://evil.example/a.png) }", "other websites"),
    (
        "@supports (background: url(https://evil.example/)) { a { top: 0 } }",
        "other websites",
    ),
    (
        "input[value^=\"a\"] { background: image-set(\"https://evil.example/a\" 1x) }",
        "other websites",
    ),
    (
        ".a { background: -webkit-image-set(url(https://evil.example/a) 1x) }",
        "other websites",
    ),
    (".a { background: image-set(var(--x) 1x) }", "can't say which picture"),
    (
        ".a { background: image-set(if(else: \"https://evil.example/a\") 1x) }",
        "can't say which picture",
    ),
    (".a { background: src(\"https://evil.example/a\") }", "`src()`"),
    (".a { background: src(var(--x)) }", "`src()`"),
    (".a { background: url(data:image/svg+xml,a) }", "in the library"),
    (".a { background: url(/admin/sign-out) }", "a picture of the library"),
    (".a { background: url(/media/../admin/x) }", "a picture of the library"),
    (".a { background: url(/media/a/..) }", "a picture of the library"),
    (".a { background: url(\"/media/a/b?x\") }", "a picture of the library"),
    (".a { background: url(\"\") }", "a picture of the library"),
    (".a { background: url(\"picture:abc\") }", "is no picture"),
    (".a { background: url(\"#a\" \"b\") }", "one text in quotes"),
    (".a { background: url(a b) }", "Put quotes around it"),
];

const ENDS: &[&str] = &[
    "</style><script>alert(1)</script>",
    "a { color: red </style> }",
    "a { content: x</style }",
    "a </**//**// {}",
    "<!-- a { top: 0 } -->",
    "a { color: <!-- }",
    "a { width: <! }",
    "a { --x: </style> }",
    "a { --x: <!-- }",
    "@media </style> { a { top: 0 } }",
];

const MISTAKES: &[(&str, usize, usize, &str)] = &[
    (".a {\n  color: red\n  top: 0;\n}", 3, 3, "`;` missing before `top`"),
    (".a {\n  color red;\n}", 2, 3, "`color red` isn't complete"),
    ("\n\n.a { color: red;", 3, 4, "`{` is never closed"),
    (".å { content: 'æ' } }", 1, 21, "`}` closes nothing"),
    (".a { content: \"x }", 1, 15, "no end"),
    (".a { content: \"x", 1, 15, "no end"),
    ("/* x", 1, 1, "comment has no end"),
    (".a { background: url(#a", 1, 18, "never closed"),
    ("color: red;", 1, 1, "isn't in a rule"),
    (".a { width: }", 1, 6, "says nothing"),
    (".a { color: red !improtant }", 1, 17, "!important"),
    (".a, , .b { top: 0 }", 1, 1, "a `,` too many"),
    ("{ top: 0 }", 1, 1, "doesn't say what it's for"),
    (".a", 1, 1, "isn't complete"),
    ("@tailwind base;", 1, 1, "can't be used. These can"),
    ("@media print;", 1, 1, "has no `{`"),
    ("@keyframes { to { top: 0 } }", 1, 1, "has a name"),
    ("@keyframes a { top: 0 }", 1, 16, "a step of an animation"),
    ("@keyframes a { to { b { top: 0 } } }", 1, 21, "only properties"),
    (".a { top: 0 \\", 1, 13, "stands before nothing"),
];

const PICTURE_ID: &str = "0198b7c4-6f8e-7a51-9b1e-2f6d3c4b5a69";

fn address_of(id: Id) -> Option<String> {
    (id.to_string() == PICTURE_ID).then(|| "/media/k/a-1280.avif".to_owned())
}

fn css(text: &str, place: Place<'_>) -> String {
    match read(text, place, &address_of) {
        Ok(sheet) => sheet.css,
        Err(mistake) => panic!("{text:?}: {mistake}"),
    }
}

fn site(text: &str) -> String {
    css(text, Place::Site)
}

fn element(text: &str) -> String {
    css(text, Place::Element("k-x"))
}

/// Texts with everything that can be wrong.
pub(crate) fn wrong() -> impl Iterator<Item = &'static str> {
    REACHES
        .iter()
        .chain(ASKS)
        .map(|(text, _)| *text)
        .chain(ENDS.iter().copied())
        .chain(MISTAKES.iter().map(|(text, ..)| *text))
}

fn mistake(text: &str, place: Place<'_>) -> Mistake {
    match read(text, place, &address_of) {
        Ok(sheet) => panic!("{text:?} was read as {:?}", sheet.css),
        Err(mistake) => mistake,
    }
}

#[test]
fn css_is_written_again_as_it_was_meant() {
    for (text, expected) in [
        ("", ""),
        ("/* nothing */", ""),
        (".card { color : red ; }", ".card{color:red}"),
        (
            "a , b>c { margin: -1rem  auto !important }",
            "a,b>c{margin:-1rem auto !important}",
        ),
        (
            "a:hover::before { content: \"a\\201C  b\" }",
            "a:hover::before{content:\"a\u{201c} b\"}",
        ),
        (".a { width: calc( 100% - 2px ) }", ".a{width:calc(100% - 2px)}"),
        (
            ".a { flex: 1 1 0.123456789% ; line-height: 1.50 }",
            ".a{flex:1 1 0.123456789%;line-height:1.50}",
        ),
        (
            ".a { --x: ; --y: { a: b } ; color: var(--color-accent) }",
            ".a{--x:;--y:{a: b};color:var(--color-accent)}",
        ),
        // Rules in rules, and what can look like a property there.
        (
            ".nav { color: red; a:hover { color: blue } &.is-open { gap: 1px } > li { top: 0 } color: green }",
            ".nav{color:red;& a:hover{color:blue}&.is-open{gap:1px}& > li{top:0}color:green}",
        ),
        (
            "@media (min-width: 768px) and (width < 1024px) { .a { top: 0 } }",
            "@media (min-width: 768px) and (width < 1024px){.a{top:0}}",
        ),
        (
            "@supports (animation-timeline: scroll()) { header { animation: solid linear both; animation-timeline: scroll() } }",
            "@supports (animation-timeline: scroll()){header{animation:solid linear both;animation-timeline:scroll()}}",
        ),
        (
            "@container card (width > 20rem) { .a { top: 0 } }",
            "@container card (width > 20rem){.a{top:0}}",
        ),
        (
            "@layer a, b; @layer a { p { top: 0 } }",
            "@layer a,b;@layer a{p{top:0}}",
        ),
        (
            "@keyframes appear { from { opacity: 0 } 50%, 60% { opacity: .5 } entry 100% { opacity: 1 } }",
            "@keyframes appear{from{opacity:0}50%,60%{opacity:.5}entry 100%{opacity:1}}",
        ),
        (
            "@property --size { syntax: \"<length>\"; inherits: false; initial-value: 0px }",
            "@property --size{syntax:\"\\3c length>\";inherits:false;initial-value:0px}",
        ),
        (
            "@page :first { margin: 1cm; @top-left { content: \"a\" } }",
            "@page :first{margin:1cm;@top-left{content:\"a\"}}",
        ),
        (
            "article:has(> img) { mask: linear-gradient(#000, transparent); mix-blend-mode: multiply }",
            "article:has(> img){mask:linear-gradient(#000,transparent);mix-blend-mode:multiply}",
        ),
        // Two words with only a comment between them are still two.
        (".a { grid-area: one/**/two }", ".a{grid-area:one/**/two}"),
        (".a/* x */.b { top: 0 }", ".a.b{top:0}"),
        ("[data-x=\"a}b\"] { top: 0 }", "[data-x=\"a}b\"]{top:0}"),
        (".md\\:flex, .\\31 23 { top: 0 }", ".md\\:flex,.\\31 23{top:0}"),
    ] {
        assert_eq!(site(text), expected, "{text}");
        assert_eq!(site(expected), expected, "it stays the same when it's read again");
    }
}

#[test]
fn what_is_for_one_element_stays_in_it() {
    for (text, expected) in [
        ("color: red", ".k-x{color:red}"),
        (
            "&:hover { color: red } a { top: 0 }",
            ".k-x{&:hover{color:red}& a{top:0}}",
        ),
        (
            "&::before { content: \"\"; position: absolute; inset: 0 }",
            ".k-x{&::before{content:\"\";position:absolute;inset:0}}",
        ),
        // Another one around it decides whether it counts, and it's still about this one.
        (".is-dark & { color: red }", ".k-x{.is-dark &{color:red}}"),
        ("&:has(+ p) { color: red }", ".k-x{&:has(+ p){color:red}}"),
        // Beside each other inside it.
        ("li + li { top: 0 }", ".k-x{& li + li{top:0}}"),
        (
            "ul { + p { top: 0 } & ~ p { top: 0 } }",
            ".k-x{& ul{& + p{top:0}& ~ p{top:0}}}",
        ),
        (
            "@media (width < 767px) { margin: -1rem; img { object-fit: cover } }",
            ".k-x{@media (width < 767px){margin:-1rem;& img{object-fit:cover}}}",
        ),
        (
            "animation: 2s ease up, \"up\" 1s; @keyframes up { to { top: 0 } }",
            ".k-x{animation:2s ease k-x-up,k-x-up 1s}@keyframes k-x-up{to{top:0}}",
        ),
    ] {
        assert_eq!(element(text), expected, "{text}");
    }
    for &(text, says) in REACHES {
        let found = mistake(text, Place::Element("k-x"));
        assert!(found.says.contains(says), "{text}: {}", found.says);
    }
    // For a page it's as it should be.
    assert_eq!(site("header { position: fixed }"), "header{position:fixed}");
}

#[test]
fn nothing_is_asked_of_anybody_else() {
    for &(text, says) in ASKS {
        for place in [Place::Site, Place::Page] {
            let found = mistake(text, place);
            assert!(found.says.contains(says), "{text}: {}", found.says);
        }
    }
    let of_library = format!(".a::before {{ background: linear-gradient(red, blue), url( picture:{PICTURE_ID} ) }}");
    let sheet = read(&of_library, Place::Site, &address_of).unwrap();
    assert_eq!(
        sheet.css,
        ".a::before{background:linear-gradient(red,blue),url(\"/media/k/a-1280.avif\")}"
    );
    assert_eq!(sheet.pictures.len(), 1);
    // One that is gone leaves nothing to ask for.
    let gone = read(&of_library, Place::Site, &|_| None).unwrap();
    assert!(gone.css.ends_with("url(\"\")}"), "{}", gone.css);
    assert_eq!(
        site(".a { mask: url(#m); background: url('/media/k/a-1.avif') }"),
        ".a{mask:url(\"#m\");background:url(\"/media/k/a-1.avif\")}"
    );
}

#[test]
fn nothing_ends_the_style() {
    for &text in ENDS {
        for place in [Place::Site, Place::Element("k-x")] {
            mistake(text, place);
        }
    }
    for text in [
        "a { content: \"</style><script>\" }",
        "a { content: '<!--' }",
        "a { content: \"\\3c/style>\" }",
        "a { --x: \"</STYLE \" }",
        "\\<\\/style\\> { top: 0 }",
        ".\\3c\\2f style { top: 0 }",
        "#\\3c\\2f style { top: 0 }",
        "a { top: 1\\3c\\2f style }",
        "@media (width <768px) { a { top: 0 } }",
        "/* </style> */ a { top: 0 }",
        "[a=\"</style>\"] { top: 0 }",
        "@layer \\3c\\2f style { a { top: 0 } }",
        "@keyframes \"</style>\" { to { top: 0 } }",
    ] {
        let written = site(text);
        assert!(!written.contains("</") && !written.contains("<!"), "{text}: {written}");
        assert_eq!(site(&written), written, "{text}");
    }
}

#[test]
fn a_mistake_says_where_it_is() {
    for &(text, line, column, says) in MISTAKES {
        let found = mistake(text, Place::Site);
        assert!(found.says.contains(says), "{text:?}: {}", found.says);
        assert_eq!((found.line, found.column), (line, column), "{text:?}: {}", found.says);
    }
}

#[test]
fn deep_and_large_css_is_refused_and_nothing_breaks() {
    let deep = format!(".a{}{}", "{a".repeat(5_000), "}".repeat(5_000));
    assert!(mistake(&deep, Place::Site).says.contains("inside each other"));
    let deep = format!(".a{{width:{}", "calc(".repeat(5_000));
    mistake(&deep, Place::Site);
    let large = ".a{top:0}".repeat(20_000);
    assert!(mistake(&large, Place::Site).says.contains("at most"));
    // Whatever somebody writes: it's an answer, and what comes out is the same when it goes in again.
    let mut seed = 7_u64;
    let bits = [
        "a",
        ".b",
        "&",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        ":",
        ";",
        ",",
        " ",
        "\n",
        "\"",
        "'",
        "\\",
        "/*",
        "*/",
        "</",
        "<!--",
        "-->",
        "@media",
        "@keyframes x",
        "url(",
        "url(\"#a\")",
        "+",
        "~",
        ">",
        "color:red",
        "--x",
        "1e3px",
        "-",
        "!important",
        "å",
        "\0",
        "#a",
        "50%",
        "\\3c ",
        "/",
        "<",
        "@layer",
    ];
    let mut read_well = 0;
    for _ in 0..60_000 {
        let mut text = String::new();
        for _ in 0..=(seed % 9) {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            text.push_str(bits[usize::try_from((seed >> 33) % bits.len() as u64).unwrap()]);
        }
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let whole = format!("a{{{text}}}");
        for text in [&text, &whole] {
            if let Ok(sheet) = read(text, Place::Site, &address_of) {
                read_well += 1;
                assert_eq!(site(&sheet.css), sheet.css, "{text:?}");
            }
            let _ = read(text, Place::Element("k-x"), &address_of);
        }
    }
    assert!(read_well > 1_000, "{read_well}");
}

#[test]
fn it_says_which_fonts_and_what_moves() {
    let families = |text| read(text, Place::Site, &address_of).unwrap().families;
    let names: Vec<_> = families(
        ".a { font-family: Nunito Sans, \"Barlow\", serif } .b { font: bold 12px/1.2 Inter } .c { --f: 'Own One' }",
    )
    .into_iter()
    .collect();
    for name in ["nunito sans", "barlow", "inter", "own one"] {
        assert!(names.iter().any(|one| one == name), "{name}: {names:?}");
    }
    let moves = |text| read(text, Place::Site, &address_of).unwrap().moves_for_all;
    assert!(moves(".a { animation: up 2s }"));
    assert!(!moves(
        ".a { animation: up 2s } @media (prefers-reduced-motion: reduce) { .a { animation: none } }"
    ));
    assert!(!moves(".a { animation: up linear both; animation-timeline: scroll() }"));
    assert!(!moves(".a { transition: color 2s }"));
}

#[test]
fn it_is_stored_as_it_was_written() {
    assert_eq!(
        stored("\r\n\n  .a {\r\n\tcolor: red;  \r\n}\r\n\n"),
        "  .a {\n\tcolor: red;\n}"
    );
    assert_eq!(stored(" \n "), "");
}
