//! The dashboard's styles, scripts and icon, built into the program.

use componentor_accounts::http::PASSKEY_SCRIPT;
use componentor_design::{FRAME, PARTS, TOKENS};
use laravel::prelude::*;

const CSS: &str = "text/css; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";

/// What a file is called, and what is in it.
type File = (&'static str, &'static [u8]);

/// The parts of the editor. `screen.js` begins, and gets the others.
const EDITOR: [File; 25] = [
    (
        "actions.js",
        include_bytes!("../../../../resources/dashboard/editor/actions.js"),
    ),
    (
        "built.js",
        include_bytes!("../../../../resources/dashboard/editor/built.js"),
    ),
    (
        "changes.js",
        include_bytes!("../../../../resources/dashboard/editor/changes.js"),
    ),
    (
        "details.js",
        include_bytes!("../../../../resources/dashboard/editor/details.js"),
    ),
    (
        "dragging.js",
        include_bytes!("../../../../resources/dashboard/editor/dragging.js"),
    ),
    (
        "holders.js",
        include_bytes!("../../../../resources/dashboard/editor/holders.js"),
    ),
    (
        "joined.js",
        include_bytes!("../../../../resources/dashboard/editor/joined.js"),
    ),
    (
        "kept.js",
        include_bytes!("../../../../resources/dashboard/editor/kept.js"),
    ),
    (
        "leaving.js",
        include_bytes!("../../../../resources/dashboard/editor/leaving.js"),
    ),
    (
        "marks.js",
        include_bytes!("../../../../resources/dashboard/editor/marks.js"),
    ),
    (
        "marks-in-text.js",
        include_bytes!("../../../../resources/dashboard/editor/marks-in-text.js"),
    ),
    (
        "notices.js",
        include_bytes!("../../../../resources/dashboard/editor/notices.js"),
    ),
    (
        "page.js",
        include_bytes!("../../../../resources/dashboard/editor/page.js"),
    ),
    (
        "paste.js",
        include_bytes!("../../../../resources/dashboard/editor/paste.js"),
    ),
    (
        "picker.js",
        include_bytes!("../../../../resources/dashboard/editor/picker.js"),
    ),
    (
        "pictures.js",
        include_bytes!("../../../../resources/dashboard/editor/pictures.js"),
    ),
    (
        "reminder.js",
        include_bytes!("../../../../resources/dashboard/editor/reminder.js"),
    ),
    (
        "rich-text.js",
        include_bytes!("../../../../resources/dashboard/editor/rich-text.js"),
    ),
    (
        "rows.js",
        include_bytes!("../../../../resources/dashboard/editor/rows.js"),
    ),
    (
        "saver.js",
        include_bytes!("../../../../resources/dashboard/editor/saver.js"),
    ),
    (
        "screen.js",
        include_bytes!("../../../../resources/dashboard/editor/screen.js"),
    ),
    (
        "stood.js",
        include_bytes!("../../../../resources/dashboard/editor/stood.js"),
    ),
    (
        "surface.js",
        include_bytes!("../../../../resources/dashboard/editor/surface.js"),
    ),
    (
        "text.js",
        include_bytes!("../../../../resources/dashboard/editor/text.js"),
    ),
    (
        "tools.js",
        include_bytes!("../../../../resources/dashboard/editor/tools.js"),
    ),
];

/// The parts of the library. They have addresses of their own, because `/dashboard/media/` has pages too.
const MEDIA: [File; 9] = [
    (
        "/dashboard/media/api.js",
        include_bytes!("../../../../resources/dashboard/media/api.js"),
    ),
    (
        "/dashboard/media/common.js",
        include_bytes!("../../../../resources/dashboard/media/common.js"),
    ),
    (
        "/dashboard/media/drop.js",
        include_bytes!("../../../../resources/dashboard/media/drop.js"),
    ),
    (
        "/dashboard/media/library.js",
        include_bytes!("../../../../resources/dashboard/media/library.js"),
    ),
    (
        "/dashboard/media/moving.js",
        include_bytes!("../../../../resources/dashboard/media/moving.js"),
    ),
    (
        "/dashboard/media/picture.js",
        include_bytes!("../../../../resources/dashboard/media/picture.js"),
    ),
    (
        "/dashboard/media/send.js",
        include_bytes!("../../../../resources/dashboard/media/send.js"),
    ),
    (
        "/dashboard/media/smaller.js",
        include_bytes!("../../../../resources/dashboard/media/smaller.js"),
    ),
    (
        "/dashboard/media/uploads.js",
        include_bytes!("../../../../resources/dashboard/media/uploads.js"),
    ),
];

/// What offers an open page's tools to an AI in the browser. `offer.js` begins, and gets the others where the browser has a use for
/// them.
const AI: [File; 5] = [
    ("ask.js", include_bytes!("../../../../resources/dashboard/ai/ask.js")),
    (
        "browser.js",
        include_bytes!("../../../../resources/dashboard/ai/browser.js"),
    ),
    (
        "offer.js",
        include_bytes!("../../../../resources/dashboard/ai/offer.js"),
    ),
    ("open.js", include_bytes!("../../../../resources/dashboard/ai/open.js")),
    (
        "tools.js",
        include_bytes!("../../../../resources/dashboard/ai/tools.js"),
    ),
];

pub fn routes(route: &mut Router) {
    route.get("/dashboard/tokens.css", || async { file(TOKENS.as_bytes(), CSS) });
    route.get("/dashboard/parts.css", || async { file(PARTS.as_bytes(), CSS) });
    route.get("/dashboard/frame.js", || async { file(FRAME.as_bytes(), JAVASCRIPT) });
    route.get("/dashboard/parts.js", || async {
        file(include_bytes!("../../../../resources/dashboard/parts.js"), JAVASCRIPT)
    });
    route.get("/dashboard/live.js", || async {
        file(include_bytes!("../../../../resources/dashboard/live.js"), JAVASCRIPT)
    });
    route.get("/dashboard/ghost.js", || async {
        file(include_bytes!("../../../../resources/dashboard/ghost.js"), JAVASCRIPT)
    });
    route.get("/dashboard/dragging.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/dragging.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/dragging.css", || async {
        file(include_bytes!("../../../../resources/dashboard/dragging.css"), CSS)
    });
    route.get("/dashboard/rows.css", || async {
        file(include_bytes!("../../../../resources/dashboard/rows.css"), CSS)
    });
    route.get("/dashboard/colors.js", || async {
        file(include_bytes!("../../../../resources/dashboard/colors.js"), JAVASCRIPT)
    });
    route.get("/dashboard/leads.js", || async {
        file(include_bytes!("../../../../resources/dashboard/leads.js"), JAVASCRIPT)
    });
    route.get("/dashboard/leads.css", || async {
        file(include_bytes!("../../../../resources/dashboard/leads.css"), CSS)
    });
    route.get("/dashboard/meanwhile.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/meanwhile.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/pressing.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/pressing.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/refresh.js", || async {
        file(include_bytes!("../../../../resources/dashboard/refresh.js"), JAVASCRIPT)
    });
    route.get("/dashboard/updates.js", || async {
        file(include_bytes!("../../../../resources/dashboard/updates.js"), JAVASCRIPT)
    });
    route.get("/dashboard/times.js", || async {
        file(include_bytes!("../../../../resources/dashboard/times.js"), JAVASCRIPT)
    });
    route.get("/dashboard/menus.js", || async {
        file(include_bytes!("../../../../resources/dashboard/menus.js"), JAVASCRIPT)
    });
    route.get("/dashboard/menus-dragging.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-dragging.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/menus-names.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-names.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/menus-picker.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-picker.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/menus-sending.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-sending.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/menus-uploads.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-uploads.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/menus-icons.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/menus-icons.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/icons-sending.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/icons-sending.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/icons.js", || async {
        file(include_bytes!("../../../../resources/dashboard/icons.js"), JAVASCRIPT)
    });
    route.get("/dashboard/icons.css", || async {
        file(include_bytes!("../../../../resources/dashboard/icons.css"), CSS)
    });
    route.get("/dashboard/menus.css", || async {
        file(include_bytes!("../../../../resources/dashboard/menus.css"), CSS)
    });
    route.get("/dashboard/types.js", || async {
        file(include_bytes!("../../../../resources/dashboard/types.js"), JAVASCRIPT)
    });
    route.get("/dashboard/types-dragging.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/types-dragging.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/types-sending.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/types-sending.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/types-settings.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/types-settings.js"),
            JAVASCRIPT,
        )
    });
    route.get("/dashboard/types.css", || async {
        file(include_bytes!("../../../../resources/dashboard/types.css"), CSS)
    });
    route.get("/dashboard/templates.css", || async {
        file(include_bytes!("../../../../resources/dashboard/templates.css"), CSS)
    });
    route.get("/dashboard/content.css", || async {
        file(include_bytes!("../../../../resources/dashboard/content.css"), CSS)
    });
    route.get("/dashboard/media.css", || async {
        file(include_bytes!("../../../../resources/dashboard/media.css"), CSS)
    });
    route.get("/dashboard/picture.css", || async {
        file(include_bytes!("../../../../resources/dashboard/picture.css"), CSS)
    });
    for (path, body) in MEDIA {
        route.get(path, move || async move { file(body, JAVASCRIPT) });
    }
    let folders: [(&str, &'static [File]); 2] = [("editor", &EDITOR), ("ai", &AI)];
    for (folder, files) in folders {
        route.get(
            &format!("/dashboard/{folder}/{{name}}"),
            move |Params(name): Params<String>| async move {
                let found = files.iter().find(|(known, _)| *known == name);
                found
                    .map(|(_, body)| file(body, JAVASCRIPT))
                    .ok_or(StatusCode::NOT_FOUND)
            },
        );
    }
    route.get("/dashboard/icon.svg", || async {
        file(
            include_bytes!("../../../../resources/dashboard/icon.svg"),
            "image/svg+xml",
        )
    });
    route.get("/dashboard/ways-in.js", || async {
        file(include_bytes!("../../../../resources/dashboard/ways-in.js"), JAVASCRIPT)
    });
    route.get("/dashboard/passkeys.js", || async { file(PASSKEY_SCRIPT, JAVASCRIPT) });
}

/// Checked every time, so an updated server never shows its pages with an old file.
fn file(body: &'static [u8], content_type: &'static str) -> Response {
    body.with_headers([("content-type", content_type), ("cache-control", "no-cache")])
        .into_response()
}
