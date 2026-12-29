use componentor_accounts::Accounts;
use componentor_design::Design;
use componentor_email::Suppliers;
use componentor_migrations::Migrations;
use laravel::Application;
use laravel::config::Config;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{MiddlewareGroup, layer};
use laravel::time::ToSpan;
use tower_http::compression::CompressionLayer;

use crate::config::hosting::Hosting;
use crate::config::installations::Installations;
use crate::emails::{self, EmailProvider};
use crate::http::middleware::{hide_staff_pages, promises_https, strict_transport_security};
use crate::installations::{self, Counted};
use crate::migrations::CONTROL_PLANE;
use crate::providers::{CRATE, ControlPlane};
use crate::sign_in::{Providers, apple};
use crate::{
    bans, deleted, fair_names, guide, hosting, leaving, no_way_in, organizations, routes, site_names, staff, unused,
};

laravel::db::migrations!(fn laravel_migrations = "database/migrations/laravel");

pub fn configure() -> ApplicationBuilder {
    configure_with(Providers::configured, Suppliers::ours())
}

/// The app with other sign-in providers and other suppliers of email than the built-in ones.
pub fn configure_with(sign_in: fn(&Config) -> Providers, suppliers: Suppliers) -> ApplicationBuilder {
    let ours = suppliers.clone();
    Application::configure()
        .with_providers(move |providers| {
            providers.add(Accounts {
                cookie: "componentor_session",
                listener: Some(|entry| Box::pin(emails::happened(entry))),
                other_proof: None,
            });
            providers.add(ControlPlane);
            providers.add(Design);
            providers.add(EmailProvider {
                suppliers: ours.clone(),
                sign_in,
            });
            providers.add(Migrations::of(&CONTROL_PLANE));
        })
        .with_middleware(|middleware, config| {
            middleware.append(layer(CompressionLayer::new()));
            if promises_https(&config.app) {
                middleware.append(strict_transport_security);
            }
            middleware.append(hide_staff_pages);
            // No route has a session unless it asks for one, with `with_session`.
            middleware.web(|web| *web = MiddlewareGroup::new());
        })
        .with_services(move |app| {
            let providers = sign_in(app.config());
            app.instance(providers);
            let counted = Counted::at_the_start(app.config());
            app.instance(counted);
            app.instance(deleted::Trouble::default());
        })
        .with_ticks(|ticks, _| {
            // Those whose owners asked for it 7 days ago.
            ticks
                .every(1.hour(), leaving::delete_due)
                .name("accounts:delete-due")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            // Those that nothing opens since 30 days ago.
            ticks
                .every(1.hour(), no_way_in::look)
                .name("accounts:no-way-in")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            // What Apple sent for sign-ins that nobody finished, and what it told us long ago.
            ticks
                .every(1.hour(), apple::clean_up_waiting)
                .name("apple:clean-up-waiting")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), apple::clean_up_notices)
                .name("apple:clean-up-notices")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            // What a copy of the app left when it stopped, what must be tried again, and what waited for more.
            ticks
                .every(1.minute(), emails::send_due)
                .immediately()
                .name("emails:send")
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), emails::clean_up)
                .name("emails:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.minute(), unused::note_that_it_runs)
                .immediately()
                .name("unused:note-that-it-runs")
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), unused::look)
                .name("unused:look")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            // Those who came back with a restored backup. At once after a start: that is when a backup is new.
            ticks
                .every(1.hour(), deleted::look)
                .immediately()
                .name("deleted:look")
                .when(|host| host.is_server());
            // What is over since long ago.
            ticks
                .every(1.hour(), bans::clean_up)
                .name("bans:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), staff::clean_up)
                .name("staff:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), site_names::clean_up)
                .name("site-names:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), fair_names::clean_up)
                .name("fair-names:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), organizations::clean_up)
                .name("organizations:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), installations::clean_up)
                .name("installations:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            ticks
                .every(1.hour(), hosting::sign_ins::clean_up)
                .name("hosting:clean-up")
                .jitter(5.minutes())
                .when(|host| host.is_server());
            // Every day, and after each start: the 24 hours count from there.
            ticks
                .every(24.hours(), fair_names::reviews::look)
                .immediately()
                .name("fair-names:look")
                .jitter(5.minutes())
                .when(|host| host.is_server());
        })
        .with_auth(|auth, _| {
            auth.discover(CRATE);
        })
        .with_seeders(|seeders, _| {
            seeders.discover(CRATE);
        })
        .with_migrations(laravel_migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(move |routing, config| {
            let providers = sign_in(config);
            let hears_back = emails::hears_back(config, &suppliers);
            let counts = Counted::at_the_start(config).0;
            if config.section::<Installations>().is_open && !counts {
                tracing::warn!("Installations aren't counted: COUNTING_WORDS_FROM has no day that has come");
            }
            if let Some(trouble) = apple::trouble(config) {
                tracing::warn!("{trouble}");
            }
            let hosts = config.section::<Hosting>().is_open();
            let opened = guide::opened(config);
            routing
                .web(move |route| routes::web::routes(route, &providers, hears_back, counts, hosts, opened))
                .health("/up");
        })
}

pub fn create() -> Application {
    configure().create()
}
