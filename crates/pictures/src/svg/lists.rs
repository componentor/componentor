//! What a drawing may contain. Whatever isn't here is left out of the copy.

/// Elements that draw, or that others draw with.
pub const ELEMENTS: &[&str] = &[
    "circle",
    "clipPath",
    "defs",
    "ellipse",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "filter",
    "g",
    "image",
    "line",
    "linearGradient",
    "marker",
    "mask",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "style",
    "svg",
    "switch",
    "symbol",
    "text",
    "textPath",
    "tspan",
    "use",
];

/// Elements whose text is shown.
pub const WITH_TEXT: &[&str] = &["text", "textPath", "tspan"];

/// Elements that say something about the drawing and are never seen in a picture. They can have names and places in
/// them, so nobody is told that they are gone.
pub const NOTES: &[&str] = &["desc", "metadata", "title"];

/// Elements that make a drawing move.
pub const MOTION: &[&str] = &[
    "animate",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "discard",
    "mpath",
    "set",
    "view",
];

/// In small letters, because these are looked for however they are written.
pub const SCRIPTS: &[&str] = &["handler", "listener", "script"];
pub const WEB_PAGES: &[&str] = &[
    "audio",
    "body",
    "canvas",
    "embed",
    "foreignobject",
    "html",
    "iframe",
    "object",
    "video",
];

/// How two layers can be mixed.
pub const BLENDS: &[&str] = &[
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

/// Other names whose values are read as those of a style. None of them is ever written, but dangers are looked for.
pub const OTHER_STYLES: &[&str] = &["clip", "cursor", "enable-background", "src"];

/// The attributes that can refer to another part. `href` is one as well.
pub const REFERENCES: &[&str] = &[
    "clip-path",
    "fill",
    "filter",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "stroke",
];

/// What each kind of reference may lead to. A browser ignores one that leads to anything else.
pub fn leads_to(property: &str) -> &'static [&'static str] {
    match property {
        "clip-path" => &["clipPath"],
        "fill" | "stroke" => &["linearGradient", "pattern", "radialGradient"],
        "filter" => &["filter"],
        "marker-end" | "marker-mid" | "marker-start" => &["marker"],
        "mask" => &["mask"],
        "linearGradient" | "radialGradient" => &["linearGradient", "radialGradient"],
        "pattern" => &["pattern"],
        "textPath" => &["path"],
        "use" => &[
            "a", "circle", "ellipse", "g", "image", "line", "path", "polygon", "polyline", "rect", "svg", "switch",
            "symbol", "text", "use",
        ],
        _ => &[],
    }
}

/// The names of colors, sorted.
#[rustfmt::skip]
pub const COLORS: &[&str] = &[
    "aliceblue", "antiquewhite", "aqua", "aquamarine", "azure", "beige",
    "bisque", "black", "blanchedalmond", "blue", "blueviolet", "brown",
    "burlywood", "cadetblue", "chartreuse", "chocolate", "coral", "cornflowerblue",
    "cornsilk", "crimson", "cyan", "darkblue", "darkcyan", "darkgoldenrod",
    "darkgray", "darkgreen", "darkgrey", "darkkhaki", "darkmagenta", "darkolivegreen",
    "darkorange", "darkorchid", "darkred", "darksalmon", "darkseagreen", "darkslateblue",
    "darkslategray", "darkslategrey", "darkturquoise", "darkviolet", "deeppink", "deepskyblue",
    "dimgray", "dimgrey", "dodgerblue", "firebrick", "floralwhite", "forestgreen",
    "fuchsia", "gainsboro", "ghostwhite", "gold", "goldenrod", "gray",
    "green", "greenyellow", "grey", "honeydew", "hotpink", "indianred",
    "indigo", "ivory", "khaki", "lavender", "lavenderblush", "lawngreen",
    "lemonchiffon", "lightblue", "lightcoral", "lightcyan", "lightgoldenrodyellow", "lightgray",
    "lightgreen", "lightgrey", "lightpink", "lightsalmon", "lightseagreen", "lightskyblue",
    "lightslategray", "lightslategrey", "lightsteelblue", "lightyellow", "lime", "limegreen",
    "linen", "magenta", "maroon", "mediumaquamarine", "mediumblue", "mediumorchid",
    "mediumpurple", "mediumseagreen", "mediumslateblue", "mediumspringgreen", "mediumturquoise", "mediumvioletred",
    "midnightblue", "mintcream", "mistyrose", "moccasin", "navajowhite", "navy",
    "oldlace", "olive", "olivedrab", "orange", "orangered", "orchid",
    "palegoldenrod", "palegreen", "paleturquoise", "palevioletred", "papayawhip", "peachpuff",
    "peru", "pink", "plum", "powderblue", "purple", "rebeccapurple",
    "red", "rosybrown", "royalblue", "saddlebrown", "salmon", "sandybrown",
    "seagreen", "seashell", "sienna", "silver", "skyblue", "slateblue",
    "slategray", "slategrey", "snow", "springgreen", "steelblue", "tan",
    "teal", "thistle", "tomato", "turquoise", "violet", "wheat",
    "white", "whitesmoke", "yellow", "yellowgreen",
];

/// The largest numbers in effects, whose work grows with them.
pub const LARGEST: &[(&str, &str, f64)] = &[
    ("feConvolveMatrix", "order", 25.0),
    ("feDropShadow", "stdDeviation", 5_000.0),
    ("feGaussianBlur", "stdDeviation", 5_000.0),
    ("feMorphology", "radius", 500.0),
    ("feTurbulence", "numOctaves", 12.0),
    ("filter", "height", 100_000.0),
    ("filter", "width", 100_000.0),
];

/// A pattern whose piece is smaller than this is repeated millions of times.
pub const SMALLEST_PATTERN: f64 = 0.001;

/// They are only seen where something refers to them.
pub const REFERRED_TO: &[&str] = &[
    "clipPath",
    "filter",
    "linearGradient",
    "marker",
    "mask",
    "pattern",
    "radialGradient",
    "symbol",
];

/// These can't be cut out or changed by an effect: they aren't drawn themselves, or are a piece of a text. A browser
/// shows no difference, and one of them prepares for it all the same, which can take long.
pub fn is_never_cut(element: &str) -> bool {
    const PIECES: &[&str] = &[
        "defs",
        "linearGradient",
        "pattern",
        "radialGradient",
        "stop",
        "textPath",
        "tspan",
    ];
    PIECES.contains(&element) || element.starts_with("fe") || element == "filter"
}
