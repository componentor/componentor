use std::sync::Arc;

use laravel::container::Registrar;
use laravel::cookie::EncryptCookies;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::PreventRequestForgery;
use laravel::session::StartSession;
use laravel::time::ToSpan;

use crate::connections;
use crate::connections::documents::{Documents, Web};
use crate::contact::{self, Office};
use crate::http::handlers::{dashboard, design, oauth};
use crate::limits;
use crate::mcp;
use crate::people::{links, setup};
use crate::refusals;

/// Registers the server's views under the `server::` namespace, built into the binary.
#[derive(Debug)]
pub struct ViewServiceProvider;

impl ServiceProvider for ViewServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.views().namespace("server", laravel::embed!("resources/views"));
    }
}

/// The design page, on a developer's own machine only (`APP_ENV=local`). Anywhere else its addresses
/// are as unknown as any other. Like the start page, it needs no session and sets no cookies.
#[derive(Debug)]
pub struct DesignServiceProvider;

impl ServiceProvider for DesignServiceProvider {
    fn register(&self, app: &mut Registrar) {
        if app.config().app.env.is_local() {
            app.routing().web(|route| {
                route
                    .without_middleware::<StartSession>()
                    .without_middleware::<EncryptCookies>()
                    .without_middleware::<PreventRequestForgery>()
                    .group(design::routes);
            });
        }
    }
}

/// The dashboard. Its pages bring their own session (`componentor_accounts::http::with_session`), so none of
/// Laravel's own middleware for it runs here.
#[derive(Debug)]
pub struct DashboardServiceProvider;

impl ServiceProvider for DashboardServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.routing().web(|route| {
            route
                .without_middleware::<StartSession>()
                .without_middleware::<EncryptCookies>()
                .without_middleware::<PreventRequestForgery>()
                .group(dashboard::routes);
        });
        app.singleton_as(async |_| Ok(Arc::new(contact::Web::default()) as Arc<dyn Office>));
        let ticks = app.ticks();
        ticks
            .every(10.minutes(), contact::call_if_due)
            .name("contact:call")
            .jitter(5.minutes())
            .when(|host| host.is_server());
        // The first when the server starts, and new ones before the last one expires.
        ticks
            .every(20.hours(), setup::show_link)
            .name("setup:show-link")
            .immediately()
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), links::clean_up)
            .name("links:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), limits::clean_up)
            .name("limits:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), refusals::clean_up)
            .name("refusals:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
    }
}

/// AI tools: signing them in, and the MCP server. What people decide about them is in the dashboard.
#[derive(Debug)]
pub struct ConnectionsServiceProvider;

impl ServiceProvider for ConnectionsServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.singleton_as(async |_| Ok(Arc::new(Web) as Arc<dyn Documents>));
        app.routing().web(|route| {
            route
                .without_middleware::<StartSession>()
                .without_middleware::<EncryptCookies>()
                .without_middleware::<PreventRequestForgery>()
                .group(|route| {
                    oauth::routes(route);
                    mcp::routes(route);
                });
        });
        app.ticks()
            .every(1.hour(), connections::clean_up)
            .name("connections:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
    }
}
