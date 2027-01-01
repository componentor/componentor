//! Tests of what a site has got itself: fonts, and CSS for all of it.

use serde_json::json;

use super::*;
use crate::files::FileKey;

fn file(hash: u8, weight: (u16, u16), is_italic: bool, covers: &[(u32, u32)]) -> FontFile {
    FontFile {
        key: FileKey::parse(&"k".repeat(43)).unwrap(),
        hash: format!("{hash:016x}"),
        bytes: 20_000,
        weight,
        is_italic,
        slant: None,
        stretch: None,
        axes: Vec::new(),
        ascent: 1.0,
        descent: 0.25,
        gap: 0.0,
        width: 0.441_3,
        covers: covers.to_vec(),
    }
}

const LATIN: &[(u32, u32)] = &[(0x20, 0x7E)];

fn with(files: &[(&str, FontFile)]) -> Design {
    files.iter().fold(Design::default(), |design, (name, file)| {
        design.with_font(name, "sans", file.clone()).unwrap().0
    })
}

#[test]
fn a_font_is_kept_in_the_design_and_used_by_its_short_name() {
    let design = with(&[
        ("Nunito Sans", file(1, (300, 700), false, LATIN)),
        ("Barlow", file(2, (400, 400), false, LATIN)),
    ]);
    let design = design
        .changed(&json!({ "font": { "text": "nunito-sans", "heading": "barlow", "quote": "barlow" } }))
        .unwrap();
    let stored = design.to_json();
    assert_eq!(Design::from_stored(&stored), design);
    assert_eq!(stored["font"]["text"], "nunito-sans");
    let css = design.to_css();
    assert!(
        css.contains("--font-text:\"Nunito Sans\",\"Nunito Sans Fallback\",system-ui, sans-serif;"),
        "{css}"
    );
    let faces = design.font_faces(&BTreeSet::new());
    let key = "k".repeat(43);
    assert!(
        faces.starts_with(&format!(
            "@font-face{{font-family:\"Barlow\";src:url(\"/fonts/{key}/0000000000000002.woff2\") format(\"woff2\");\
             font-display:swap;font-weight:400}}"
        )),
        "{faces}"
    );
    assert!(faces.contains("font-weight:300 700}"), "{faces}");
    assert!(
        faces.contains(
            "@font-face{font-family:\"Barlow Fallback\";src:local(\"Arial\"),local(\"Roboto\");font-weight:1 1000;\
             size-adjust:100%;ascent-override:100%;descent-override:25%;line-gap-override:0%}"
        ),
        "{faces}"
    );
    assert_eq!(design.tokens_with_font("barlow"), ["font.heading", "font.quote"]);
    let first = |has_headings| {
        let (files, is_ours) = design.first_fonts(has_headings);
        (
            files
                .iter()
                .map(|one| one[one.len() - 7..one.len() - 6].to_owned())
                .collect::<Vec<_>>(),
            is_ours,
        )
    };
    assert_eq!(first(false), (vec!["1".to_owned()], false));
    assert_eq!(first(true), (vec!["1".to_owned(), "2".to_owned()], false));
    assert_eq!(Design::default().first_fonts(true), (vec![], true));

    let without = design.without_font("barlow", None).unwrap();
    assert_eq!(without.to_json()["font"], json!({ "text": "nunito-sans" }));
    assert!(!without.font_faces(&BTreeSet::new()).contains("Barlow"));
    assert!(design.without_font("other", None).is_none());
    assert!(design.changed(&json!({ "font": { "text": "other" } })).is_err());
}

#[test]
fn a_file_takes_the_place_of_one_for_the_same_words() {
    let files = |design: &Design| -> Vec<String> {
        let (_, family) = design.fonts().iter().next().unwrap();
        family.files.iter().map(|file| file.hash[15..].to_owned()).collect()
    };
    let latin = file(1, (400, 400), false, LATIN);
    let design = with(&[
        ("Barlow", file(5, (700, 700), false, LATIN)),
        ("Barlow", latin.clone()),
        ("barlow", file(3, (400, 400), true, LATIN)),
        ("Barlow", file(4, (400, 400), false, &[(0x100, 0x17F)])),
    ]);
    assert_eq!(files(&design), ["1", "4", "3", "5"]);
    let faces = design.fonts().faces(&BTreeSet::from(["barlow"]));
    assert!(faces.contains("font-weight:400;unicode-range:U+20-7e}"), "{faces}");
    assert!(faces.contains("font-weight:400;unicode-range:U+100-17f}"), "{faces}");
    assert!(faces.contains("font-weight:400;font-style:italic}"), "{faces}");
    assert!(
        faces.contains("font-weight:501 1000;"),
        "the bold one has a fallback of its own: {faces}"
    );
    // The same words and at least the same characters.
    let more = file(6, (400, 400), false, &[(0x20, 0xFF)]);
    assert_eq!(
        files(&design.with_font("Barlow", "sans", more).unwrap().0),
        ["6", "4", "3", "5"]
    );
    assert_eq!(
        files(&design.with_font("Barlow", "sans", latin).unwrap().0),
        ["1", "4", "3", "5"]
    );
    let one_less = design.without_font("barlow", Some("0000000000000004")).unwrap();
    assert_eq!(files(&one_less), ["1", "3", "5"]);
    assert!(design.without_font("barlow", Some("9")).is_none());
}

#[test]
fn a_name_is_one_that_can_be_in_css() {
    let new = |name: &str| Design::default().with_font(name, "sans", file(1, (400, 400), false, LATIN));
    for (name, short) in [
        ("Nunito Sans", "nunito-sans"),
        ("  Føre   Blå 2 ", "fore-bla-2"),
        ("Sans", "sans-2"),
        ("明朝", "font"),
        (
            "A very long name of a font that never ends",
            "a-very-long-name-of-a-font",
        ),
    ] {
        assert_eq!(new(name).unwrap().1, short);
    }
    for name in ["", " ", "a\"b", "a\\b", "a;}b", "</style>", &"x".repeat(61), "url(x)/"] {
        assert!(new(name).is_err(), "{name}");
    }
    let mut design = Design::default();
    for number in 0..20 {
        design = design
            .with_font(&format!("Font {number}"), "serif", file(1, (400, 400), false, LATIN))
            .unwrap()
            .0;
    }
    assert!(
        design
            .with_font("One more", "serif", file(1, (400, 400), false, LATIN))
            .is_err()
    );
    assert!(
        design
            .with_font("font 3", "serif", file(2, (700, 700), false, LATIN))
            .is_ok()
    );
}

#[test]
fn what_is_stored_can_not_harm_the_site() {
    let good = with(&[("Barlow", file(1, (400, 400), false, LATIN))]).to_json();
    let change = |path: &str, value: Json| {
        let mut json = good.clone();
        *json.pointer_mut(&format!("/fonts/barlow{path}")).unwrap() = value;
        json
    };
    for wrong in [
        change("/name", json!("a\"}*{display:none")),
        change("/like", json!("x")),
        change("/files", json!([])),
        change("/files/0/key", json!("../../secret")),
        change("/files/0/hash", json!("../x")),
        change("/files/0/weight", json!(["400;}", 400])),
        change("/files/0/covers", json!("20-7e;}")),
        change("/files/0/width", json!(0)),
    ] {
        let design = Design::from_stored(&wrong);
        assert!(design.fonts().is_empty(), "{wrong}");
        assert_eq!(design.to_json(), wrong, "it's kept for the version that can read it");
    }
    // Nobody can say that there is a file.
    assert!(Design::default().changed(&good).is_err());
}

#[test]
fn css_for_the_whole_site_is_a_part_of_the_design() {
    let design = Design::default()
        .changed(&json!({ "css": "\n.card { color: var(--color-accent) }\r\n" }))
        .unwrap();
    assert_eq!(design.css(), ".card { color: var(--color-accent) }");
    assert_eq!(Design::from_stored(&design.to_json()), design);
    let (css, _) = design.own_css(&|_| None).unwrap();
    assert_eq!(css, "@layer custom.site{.card{color:var(--color-accent)}}");
    let error = design
        .changed(&json!({ "css": "a {\n color red }" }))
        .unwrap_err()
        .to_string();
    assert!(error.contains("line 2, character 2"), "{error}");
    assert!(design.changed(&json!({ "css": 5 })).is_err());
    assert_eq!(design.changed(&json!({ "css": null })).unwrap(), Design::default());
    // What can't be read any longer isn't shown, and isn't lost.
    let old = Design::from_stored(&json!({ "css": "a { color: </style>" }));
    assert!(old.own_css(&|_| None).is_none());
    assert_eq!(old.to_json(), json!({ "css": "a { color: </style>" }));
    // A font that only the CSS names is there too.
    let fonts = with(&[("Barlow", file(1, (400, 400), false, LATIN))]);
    let named = fonts.changed(&json!({ "css": "p { font: 1rem barlow }" })).unwrap();
    let (_, families) = named.own_css(&|_| None).unwrap();
    assert!(named.font_faces(&BTreeSet::new()).is_empty() && named.font_faces(&families).contains("Barlow"));
}

#[test]
fn many_ranges_become_fewer() {
    let ranges: Vec<_> = (0..500).map(|n| (n * 10 + n * n, n * 10 + n * n + 3)).collect();
    let fewer = fewer_ranges(&ranges);
    assert!(fewer.len() <= 60 && fewer.len() > 40, "{}", fewer.len());
    let is_in = |letter: u32| fewer.iter().any(|(from, to)| (*from..=*to).contains(&letter));
    assert!(ranges.iter().all(|(from, to)| is_in(*from) && is_in(*to)));
    assert_eq!(fewer_ranges(&ranges[..10]), ranges[..10]);
}
