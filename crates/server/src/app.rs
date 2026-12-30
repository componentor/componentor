use std::time::Duration;

use componentor_accounts::Accounts;
use componentor_accounts::http::{promises_https, strict_transport_security};
use componentor_design::Design;
use componentor_migrations::Migrations;
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::http::layer;
use laravel::http::middleware::Timeout;
use tower::util::MapRequestLayer;
use tower_http::compression::CompressionLayer;

use crate::api::ApiServiceProvider;
use crate::backup::BackupServiceProvider;
use crate::backup::upgrade::BeforeMigrating;
use crate::config::database::{CHANGES_WAIT, changes_wait};
use crate::config::https::Https;
use crate::http::{long_address, other_address};
use crate::live::LiveServiceProvider;
use crate::media::MediaServiceProvider;
use crate::migrations::SITE;
use crate::people::passwords;
#[cfg(unix)]
use crate::plugins::{PluginsServiceProvider, with_plugins};
use crate::providers::{
    ConnectionsServiceProvider, DashboardServiceProvider, DesignServiceProvider, ViewServiceProvider,
};
use crate::routes;
use crate::start::StartServiceProvider;
use crate::updates::UpdatesServiceProvider;

laravel::db::migrations!(fn laravel_migrations = "database/migrations/laravel");

pub fn configure() -> ApplicationBuilder {
    let app = Application::configure();
    #[cfg(unix)]
    let app = app.with_errors(crate::updates::elsewhere::listen);
    app.with_providers(|providers| {
        // First, so that nothing touches the database while a backup takes its place.
        providers.add(BackupServiceProvider);
        // Not the name that componentor.com uses: on `localhost`, both apps would get the same cookie.
        providers.add(Accounts {
            cookie: "componentor_site_session",
            listener: None,
            other_proof: Some(|person| Box::pin(passwords::has(person))),
        });
        providers.add(StartServiceProvider);
        providers.add(UpdatesServiceProvider);
        #[cfg(unix)]
        {
            providers.add(PluginsServiceProvider);
            providers.add(crate::emails::EmailsServiceProvider);
        }
        providers.add(Design);
        providers.add(ViewServiceProvider);
        providers.add(DashboardServiceProvider);
        providers.add(ApiServiceProvider);
        providers.add(LiveServiceProvider);
        providers.add(MediaServiceProvider);
        providers.add(ConnectionsServiceProvider);
        providers.add(DesignServiceProvider);
        providers.add(
            Migrations::of(&SITE)
                .keeping(&BeforeMigrating)
                .repaired_by(&["restore", "restore:clean-up"]),
        );
    })
    .with_middleware(|middleware, config| {
        middleware.append(layer(MapRequestLayer::new(long_address::keep)));
        middleware.append(layer(CompressionLayer::new()));
        if changes_wait(&config.database) {
            // The framework gives a request 30 seconds. Here it can wait for another change first.
            middleware.append(Timeout::after(CHANGES_WAIT + Duration::from_secs(30)));
        }
        if promises_https(&config.app) && config.section::<Https>().always {
            middleware.append(strict_transport_security);
        }
        #[cfg(unix)]
        middleware.append(with_plugins);
    })
    .with_errors(other_address::explain)
    .with_migrations(laravel_migrations())
    .with_schema(laravel::db::schema!("database/schema"))
    .with_routing(|routing, _| {
        routing.web(routes::web::routes).api(routes::api::routes).health("/up");
    })
}

pub fn create() -> Application {
    configure().create()
}
