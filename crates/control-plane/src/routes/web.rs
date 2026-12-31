use std::sync::Arc;

use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::config::hosting::Hosting;
use crate::guide::{self, Opened, Page};
use crate::http::handlers::{
    account, apple, assets, blocked, cases, emails, fair_names, hosting, installations, invitations,
    leaving_a_provider, legal, notices, organizations, overview, pages, passkeys, reports, safety, second_step,
    security, sign_in, site_names, staff, staff_organizations, staff_sites, your_data,
};
use crate::http::middleware::{account_page, for_staff, with_session};
use crate::installations::LONGEST;
use crate::legal::{
    HOSTING_TERMS, HOSTING_TERMS_IN_NORWEGIAN, PRIVACY, PRIVACY_IN_NORWEGIAN, TERMS, TERMS_IN_NORWEGIAN,
};
use crate::sign_in::Providers;
use crate::sign_in::apple::{KEY, LONGEST_REPLY};

const LEGAL: [&str; 4] = [TERMS, PRIVACY, TERMS_IN_NORWEGIAN, PRIVACY_IN_NORWEGIAN];

/// The public site is the same for everyone, so it has no session and no cookies, and is safe to
/// cache. A route that needs a session asks for it with `http::middleware::with_session`.
pub fn routes(
    route: &mut Router,
    providers: &Providers,
    hears_back: bool,
    counts: bool,
    hosts: &Hosting,
    opened: Option<Opened>,
) {
    let facts = opened.as_ref().map(|opened| Arc::clone(&opened.facts));
    let the_same = facts.clone();
    route.get("/", move || pages::home(facts.clone()));
    route.get("/download", move || pages::download(the_same.clone()));
    let mut listed = vec!["/", "/download"];
    for (path, view) in pages::TOPICS {
        let facts = opened.as_ref().map(|opened| Arc::clone(&opened.facts));
        route.get(path, move || pages::topic(path, view, facts.clone()));
        listed.push(path);
    }
    listed.extend(
        opened
            .iter()
            .flat_map(|opened| opened.pages.iter().map(|page| page.address)),
    );
    if !providers.is_empty() {
        listed.extend(LEGAL);
        if hosts.is_for_everyone() {
            listed.extend([HOSTING_TERMS, HOSTING_TERMS_IN_NORWEGIAN]);
        }
    }
    let listed: Arc<[&'static str]> = listed.into();
    route.get("/sitemap.xml", move || pages::sitemap(Arc::clone(&listed)));
    for file in assets::files() {
        let (facts, has_apple) = (
            opened.as_ref().map(|opened| Arc::clone(&opened.facts)),
            providers.has(KEY),
        );
        let has_hosting = !providers.is_empty() && hosts.is_for_everyone();
        if file.path == assets::FOR_AI_TOOLS && (facts.is_some() || has_apple || has_hosting) {
            route.get(file.path, move || {
                assets::for_ai_tools(facts.clone(), has_apple, has_hosting)
            });
        } else {
            route.get(file.path, assets::show);
        }
    }
    // Without a way to sign in there are no such pages, and their addresses are like any other that
    // doesn't exist.
    if !providers.is_empty() {
        for file in [
            &assets::TOKENS_CSS,
            &assets::PARTS_CSS,
            &assets::FRAME_JS,
            &assets::ACCOUNT_CSS,
            &assets::ACCOUNT_JS,
            &assets::NAMES_JS,
            &assets::INVITATION_JS,
        ] {
            route.get(file.path, assets::show);
        }
        // Everyone sees the same here, so these have no session.
        route.middleware(account_page).group(|route| {
            if hosts.is_open() {
                route.get(HOSTING_TERMS, legal::for_hosting);
                route.get(HOSTING_TERMS_IN_NORWEGIAN, legal::for_hosting);
            }
            for address in LEGAL {
                route.get(address, legal::show);
                route.get(&format!("{address}/{{day}}"), legal::old);
            }
        });
        route
            .middleware(with_session())
            .group(|route| account_routes(route, providers, opened.is_some()));
        route.prefix(staff::STAFF).middleware(for_staff()).group(staff_routes);
        if hosts.is_open() {
            route.middleware(for_staff()).group(|route| {
                route.get(staff_sites::SITES, staff_sites::show);
            });
        }
    }
    // Apple posts to these from its own site, where our cookie stays out.
    if providers.has(KEY) {
        route
            .post("/auth/apple/callback", apple::take_reply)
            .middleware(LimitBody::bytes(LONGEST_REPLY));
        route
            .post(apple::NOTICES, apple::take_notice)
            .middleware(LimitBody::bytes(apple::LONGEST_NOTICE));
    }
    // The supplier of our emails calls this, if it does such a thing and is set up.
    if !providers.is_empty() && hears_back {
        route
            .post(emails::REPORTS, emails::report)
            .middleware(LimitBody::megabytes(1));
    }
    if counts {
        route
            .post(installations::ADDRESS, installations::call)
            .middleware(LimitBody::bytes(LONGEST));
    }
    if !providers.is_empty() && hosts.is_open() {
        route.get(assets::HOSTING_JS.path, assets::show);
        route.middleware(with_session()).group(hosting_routes);
        // Programs call these, which prove who they are in each call.
        route
            .post(hosting::WISHES, hosting::wishes)
            .middleware(LimitBody::bytes(componentor_hosting_wire::LONGEST));
        route
            .post(hosting::SIGN_INS, hosting::exchange)
            .middleware(LimitBody::bytes(hosting::LONGEST_EXCHANGE));
    }
    if let Some(opened) = opened {
        guide_routes(route, opened.pages);
    }
    route.fallback(pages::not_found);
}

/// Only while it's open. Before that, its addresses are like any other that doesn't exist.
fn guide_routes(route: &mut Router, guide: Vec<Arc<Page>>) {
    for file in [&assets::GUIDE_CSS, &assets::GUIDE_JS] {
        route.get(file.path, assets::show);
    }
    if let Some(first) = guide.first().map(|page| page.address) {
        route.get(guide::START, move || async move { Redirect::to(first) });
    }
    for page in guide {
        route.get(page.address, move || pages::guide(Arc::clone(&page)));
    }
}

/// `has_downloads` says whether there is a Componentor to download.
fn account_routes(route: &mut Router, providers: &Providers, has_downloads: bool) {
    for provider in providers.iter() {
        let key = provider.key();
        route.post(&format!("/auth/{key}"), move |session: Session, request: Request| {
            sign_in::start(key, session, request)
        });
        route.get(
            &if provider.posts_back() {
                format!("/auth/{key}/return")
            } else {
                format!("/auth/{key}/callback")
            },
            move |session: Session, request: Request| sign_in::finish(key, session, request),
        );
    }
    route.get("/sign-in", sign_in::show);
    route.get("/sign-in/new-login", sign_in::new_login);
    route.post("/sign-in/new-login/create", sign_in::create);
    route.post("/sign-in/new-login/forget", sign_in::forget);
    route.get("/sign-in/second-step", second_step::show);
    route.post("/sign-in/second-step", second_step::try_code);
    route.post("/sign-in/second-step/forget", second_step::forget);
    route.get("/sign-in/undo", safety::show);
    route.post("/sign-in/undo", safety::undo);
    route.post("/sign-in/passkey", passkeys::ask);
    route.post("/sign-in/passkey/answer", passkeys::finish);

    route.get(overview::OVERVIEW, move |session: Session| {
        overview::show(session, has_downloads)
    });
    route.get(security::SECURITY, security::show);
    route.get(blocked::PAGE, blocked::show);
    route.post("/account/blocked/appeal", blocked::appeal);
    route.get("/account/details", your_data::details);
    route.post("/account/details/name", your_data::rename);
    route.post("/account/details/email", your_data::choose_contact);
    route.get(site_names::NAMES, site_names::list);
    route.post(site_names::NAMES, site_names::reserve);
    route.get("/account/names/new", site_names::new);
    route.post("/account/names/check", site_names::check);
    route.get("/account/names/{id}", site_names::show);
    route.get("/account/names/{id}/release", site_names::about_releasing);
    route.post("/account/names/{id}/release", site_names::release);
    route.post("/account/names/{id}/take-back", site_names::take_back);
    route.get(organizations::ORGANIZATIONS, organizations::list);
    route.post(organizations::ORGANIZATIONS, organizations::create);
    route.get(organizations::NEW, organizations::new);
    route.prefix("/account/organizations/{id}").group(organization_routes);
    route.get(invitations::PAGE, invitations::show);
    route.post(invitations::PAGE, invitations::open);
    route.get(invitations::OPENED_PAGE, invitations::opened);
    route.post("/invitation/accept", invitations::accept);
    route.post("/invitation/forget", invitations::forget);
    route.get("/account/cases/{id}", cases::show);
    route.post("/account/cases/{id}/answer", cases::answer);
    route.post("/account/cases/{id}/appeal", cases::appeal);
    route.get(notices::NOTICES, notices::list);
    route.post("/account/notices/{id}/close", notices::close);
    route.get("/account/data", your_data::about_download);
    route.post("/account/data", your_data::download);
    route.get("/account/delete", your_data::about_deleting);
    route.post("/account/delete", your_data::delete);
    route.post("/account/keep", your_data::keep);
    route.post("/account/reachable", emails::works_again);
    route.get("/account/confirm", account::confirm);
    route.post("/account/confirm", account::confirm_with_code);
    route.post("/account/logins", account::connect_waiting);
    route.get(
        "/account/logins/{id}/disconnect",
        leaving_a_provider::about_disconnecting,
    );
    route.post("/account/logins/{id}/remove", account::remove_login);
    route.get("/account/passkeys/new", passkeys::new);
    route.post("/account/passkeys/ask", passkeys::ask_for_new);
    route.post("/account/passkeys", passkeys::add);
    route.post("/account/passkeys/{id}/remove", passkeys::remove);
    route.get("/account/two-factor/app", second_step::new_app);
    route.post("/account/two-factor/app", second_step::save_app);
    route.post("/account/two-factor/app/remove", second_step::remove_app);
    route.get("/account/two-factor/codes", second_step::codes_to_turn_on);
    route.post("/account/two-factor/codes", second_step::turn_on);
    route.get("/account/recovery-codes", second_step::recovery_codes);
    route.post("/account/recovery-codes", second_step::save_recovery_codes);
    route.post("/account/two-factor/off", second_step::turn_off);
    route.post("/sign-out", account::sign_out);
    route.post("/sign-out-everywhere", account::sign_out_everywhere);
}

/// Sites that we run for people.
fn hosting_routes(route: &mut Router) {
    route.post("/account/names/{id}/site", hosting::make);
    route.get("/account/names/{id}/site/wait", hosting::wait);
    route.post("/account/names/{id}/site/start", hosting::start);
    route.post("/account/names/{id}/site/stop", hosting::stop);
    route.get("/account/names/{id}/site/delete", hosting::about_deleting);
    route.post("/account/names/{id}/site/delete", hosting::delete);
    route.post("/account/names/{id}/site/bring-back", hosting::bring_back);
    route.get("/account/sites/{id}/sign-in", hosting::sign_in);
    // Also for people without an account.
    route.get(reports::REPORT, reports::show);
    route.post(reports::REPORT, reports::send);
}

/// For its members. Everyone else gets "not found".
fn organization_routes(route: &mut Router) {
    route.get("/", organizations::show);
    route.post("/name", organizations::rename);
    route.get("/two-factor", organizations::about_two_factor);
    route.post("/two-factor", organizations::demand_two_factor);
    route.get("/delete", organizations::about_deleting);
    route.post("/delete", organizations::delete);
    route.get("/members/{person}", organizations::member);
    route.post("/members/{person}/role", organizations::set_role);
    route.post("/members/{person}/remove", organizations::remove);
    route.get("/leave", organizations::about_leaving);
    route.post("/leave", organizations::leave);
    route.post("/invitations", organizations::invite);
    route.post("/invitations/{invitation}/cancel", organizations::cancel_invitation);
    route.get("/ownership", organizations::about_ownership);
    route.post("/ownership", organizations::answer_ownership);
    route.get("/stop", organizations::stop);
    route.post("/stop/appeal", organizations::appeal);
}

/// Everyone but staff gets the same as for an address without a page.
fn staff_routes(route: &mut Router) {
    route.get("/", staff::show);
    route.post("/find", staff::find);
    route.get("/installations", installations::show);
    route.get("/people/{id}", staff::person);
    route.post("/people/{id}/block", staff::block);
    route.post("/blocks/{id}/lift", staff::lift);
    route.post("/blocks/{id}/keep", staff::reject);
    route.get("/organizations/{id}", staff_organizations::show);
    route.post("/organizations/{id}/stop", staff_organizations::stop);
    route.post("/organizations/{id}/owner", staff_organizations::ask);
    route.post("/organizations/{id}/end", staff_organizations::start_end);
    route.post("/organizations/{id}/owner/stop", staff_organizations::stop_asking);
    route.post("/stops/{id}/lift", staff_organizations::lift);
    route.post("/stops/{id}/keep", staff_organizations::reject);
    route.get("/reviews/{id}", fair_names::review);
    route.post("/reviews/{id}/fine", fair_names::fine);
    route.get("/reviews/{id}/warn", fair_names::about_warning);
    route.post("/reviews/{id}/warn", fair_names::warn_owner);
    route.get("/complaints/new", fair_names::new_complaint);
    route.post("/complaints", fair_names::add_complaint);
    route.get("/complaints/{id}", fair_names::complaint);
    route.post("/complaints/{id}/close", fair_names::close_complaint);
    route.get("/cases/{id}", fair_names::case);
    route.post("/cases/{id}/email", fair_names::email);
    route.post("/cases/{id}/decide", fair_names::decide);
    route.post("/cases/{id}/keep-all", fair_names::keep_all);
    route.post("/cases/{id}/undo", fair_names::undo);
    route.post("/cases/{id}/reject", fair_names::reject);
}
