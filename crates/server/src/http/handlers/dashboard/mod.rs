//! The dashboard (record 0006). Its pages are made here, and work before any script has loaded, except that
//! browsers only offer passkeys to scripts. Whoever has none uses a password.
//!
//! Every page but the files has a session, and is never cached. What someone may do is asked of the core at
//! each request, and the pages only hide what it would refuse.

mod building;
mod confirm;
pub mod connect;
mod content;
mod files;
mod from_there;
mod home;
mod icons;
mod invitation;
mod leads;
mod link;
mod live;
mod log;
mod meanwhile;
mod media;
mod menus;
mod passkey;
mod password;
#[cfg(unix)]
mod personal_data;
#[cfg(unix)]
mod plugins;
mod preview;
mod profile;
mod settings;
mod setup;
mod sign_in;
mod templates;
mod tools;
mod types;
mod updates;
mod users;
mod visit;

use componentor_accounts::http::with_session;
use laravel::prelude::*;

pub fn routes(route: &mut Router) {
    route.group(files::routes);
    route.middleware(with_session()).group(|route| {
        route.get("/dashboard", home::show);
        route.get("/dashboard/live", live::stream);
        route.get(log::LOG, log::show);
        route.get("/dashboard/log/report", log::report);
        route.get("/dashboard/link", link::show);
        route.post("/dashboard/link", link::open);

        route.get("/dashboard/setup", setup::languages);
        route.post("/dashboard/setup", setup::choose_language);
        route.get("/dashboard/setup/site", setup::show);
        route.post("/dashboard/setup/site", setup::finish);
        route.post("/dashboard/setup/passkey", setup::ask);

        route.get("/dashboard/sign-in", sign_in::show);
        route.post("/dashboard/sign-in", sign_in::with_passkey);
        route.post("/dashboard/sign-in/passkey", sign_in::ask);
        route.post("/dashboard/sign-in/password", sign_in::with_password);
        route.get("/dashboard/sign-in/code", sign_in::code);
        route.post("/dashboard/sign-in/code", sign_in::with_code);
        route.get("/dashboard/sign-in/link", sign_in::link);
        route.post("/dashboard/sign-in/link", sign_in::with_link);
        route.get(from_there::START, from_there::start);
        route.get(from_there::BACK, from_there::back);
        route.post("/dashboard/sign-out", sign_in::sign_out);

        route.get("/dashboard/confirm", confirm::show);
        route.post("/dashboard/confirm", confirm::with_passkey);
        route.post("/dashboard/confirm/passkey", confirm::ask);
        route.post("/dashboard/confirm/code", confirm::with_code);
        route.post("/dashboard/confirm/password", confirm::with_password);

        route.get("/dashboard/invitation", invitation::show);
        route.post("/dashboard/invitation", invitation::accept);
        route.post("/dashboard/invitation/passkey", invitation::ask);

        connect::routes(route);
        building::routes(route);
        content::routes(route);
        media::routes(route);
        icons::routes(route);
        leads::routes(route);
        menus::routes(route);
        #[cfg(unix)]
        personal_data::routes(route);
        #[cfg(unix)]
        plugins::routes(route);
        templates::routes(route);
        preview::routes(route);
        settings::routes(route);
        tools::routes(route);
        types::routes(route);
        updates::routes(route);

        route.get("/dashboard/users", users::list);
        route.get("/dashboard/users/invite", users::new);
        route.post("/dashboard/users/invite", users::invite);
        route.post("/dashboard/users/invitations/{id}/cancel", users::cancel);
        route.get("/dashboard/users/{id}", users::show);
        route.post("/dashboard/users/{id}/role", users::change_role);
        route.post("/dashboard/users/{id}/remove", users::remove);

        route.get("/dashboard/profile", profile::show);
        route.post("/dashboard/profile/name", profile::rename);
        route.post("/dashboard/profile/look", profile::choose_look);
        route.get("/dashboard/profile/passkeys/new", profile::new_passkey);
        route.post("/dashboard/profile/passkeys/ask", profile::ask);
        route.post("/dashboard/profile/passkeys", profile::add_passkey);
        route.post("/dashboard/profile/passkeys/{id}/remove", profile::remove_passkey);
        route.get("/dashboard/profile/password", profile::password);
        route.post("/dashboard/profile/password", profile::set_password);
        route.post("/dashboard/profile/password/remove", profile::remove_password);
        route.get("/dashboard/profile/codes", profile::codes);
        route.post("/dashboard/profile/codes", profile::save_codes);
        route.post("/dashboard/profile/sessions", profile::end_others);
        route.post("/dashboard/profile/sessions/{id}/end", profile::end_one);
    });
}
