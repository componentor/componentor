//! The dashboard's styles, scripts and icon, built into the program.

use componentor_accounts::http::PASSKEY_SCRIPT;
use componentor_design::{FRAME, PARTS, TOKENS};
use laravel::prelude::*;

const CSS: &str = "text/css; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";

/// The parts of the editor. `screen.js` begins, and gets the others.
const EDITOR: [(&str, &[u8]); 13] = [
    (
        "actions.js",
        include_bytes!("../../../../resources/dashboard/editor/actions.js"),
    ),
    (
        "changes.js",
        include_bytes!("../../../../resources/dashboard/editor/changes.js"),
    ),
    (
        "dragging.js",
        include_bytes!("../../../../resources/dashboard/editor/dragging.js"),
    ),
    (
        "marks.js",
        include_bytes!("../../../../resources/dashboard/editor/marks.js"),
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
        "saver.js",
        include_bytes!("../../../../resources/dashboard/editor/saver.js"),
    ),
    (
        "screen.js",
        include_bytes!("../../../../resources/dashboard/editor/screen.js"),
    ),
    (
        "surface.js",
        include_bytes!("../../../../resources/dashboard/editor/surface.js"),
    ),
    (
        "text.js",
        include_bytes!("../../../../resources/dashboard/editor/text.js"),
    ),
];

/// The parts of the library. They have addresses of their own, because `/dashboard/media/` has pages too.
const MEDIA: [(&str, &[u8]); 9] = [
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
    route.get("/dashboard/meanwhile.js", || async {
        file(
            include_bytes!("../../../../resources/dashboard/meanwhile.js"),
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
    route.get("/dashboard/menus.css", || async {
        file(include_bytes!("../../../../resources/dashboard/menus.css"), CSS)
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
    route.get("/dashboard/editor/{name}", |Params(name): Params<String>| async move {
        let found = EDITOR.iter().find(|(known, _)| *known == name);
        found
            .map(|(_, body)| file(body, JAVASCRIPT))
            .ok_or(StatusCode::NOT_FOUND)
    });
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
