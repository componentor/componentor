//! The HTTP API for content, under `/api/v1` (record 0001, decision 48).
//!
//! It holds no rules of its own. Each request goes to one of the core's shared
//! [operations](componentor_core::operations), and what comes out is its answer. Only the files of pictures are
//! received and sent [elsewhere](crate::media).
//!
//! | Module | What it does |
//! |---|---|
//! | `callers` | finds out who is calling. Without a caller nothing is answered |
//! | `endpoints` | the one list of what the API can do. Routes and documentation both come from it |
//! | `perform` | reads a request, calls the operation, and gives its result |
//! | `pictures` | the same for the library of pictures, where files go in and out |
//! | `fonts` | the same for the site's own fonts |
//! | `types`, `pointing` | content types, and what a field can point at |
//! | `plugins` | what plugins have in the API |
//! | `answer` | errors as answers |
//! | `document` | the documentation, as OpenAPI |
//! | `schemas` | what the documents that go in and out look like |
//! | `host` | the clock and random source |

pub(crate) mod answer;
mod callers;
mod document;
mod endpoints;
pub(crate) mod fonts;
mod host;
pub(crate) mod icons;
pub(crate) mod menus;
mod perform;
pub(crate) mod pictures;
#[cfg(unix)]
mod plugins;
pub(crate) mod pointing;
mod schemas;
pub(crate) mod types;

use std::sync::Arc;

use componentor_accounts::http::with_session_for_api;
use laravel::axum::extract::Request as RawRequest;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::media::{Uploads, patience};

pub(crate) use answer::{describe, log};
pub use callers::{Callers, SignedInOrConnected};
pub use document::document;
pub use endpoints::{
    ENDPOINTS, Endpoint, Method, OnFonts, OnIcons, OnMenus, OnPictures, OnTypes, Operation, Parameter,
};
pub use host::ServerHost;
pub(crate) use perform::{front_page_change, search_changes};
pub(crate) use pointing::MOST_POINTED;
pub(crate) use schemas::{object, schemas};

/// Registers what the API needs.
#[derive(Debug)]
pub struct ApiServiceProvider;

impl ServiceProvider for ApiServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| Ok(ServerHost::start()?));
        app.singleton_as(async |_| Ok(Arc::new(SignedInOrConnected) as Arc<dyn Callers>));
    }
}

/// A page takes 2 MiB at most, and what is around it a little more.
const LARGEST_BODY: usize = 4 * 1024 * 1024;

/// Every endpoint of the list.
pub fn routes(route: &mut Router) {
    route.middleware(with_session_for_api()).group(endpoints);
}

fn endpoints(route: &mut Router) {
    #[cfg(unix)]
    plugins::routes(route);
    for endpoint in ENDPOINTS {
        let path = format!("/v1{}", endpoint.path);
        if endpoint.takes_file {
            let handler = move |callers: Inject<dyn Callers>,
                                host: Inject<ServerHost>,
                                uploads: Inject<Uploads>,
                                request: RawRequest| async move {
                let (host, uploads): (Arc<ServerHost>, Arc<Uploads>) = (host.into(), uploads.into());
                match endpoint.operation {
                    Operation::Fonts(_) => fonts::receive(endpoint, &*callers, &host, &uploads, request).await,
                    _ => pictures::receive(endpoint, &*callers, host, &uploads, request).await,
                }
            };
            // It counts for itself, so that whoever sends too much is told so, and in the right words.
            let added = route.post(&path, handler);
            added.middleware((LimitBody::none(), patience()));
            continue;
        }
        let handler = move |callers: Inject<dyn Callers>, host: Inject<ServerHost>, request: Request| async move {
            answer::to(endpoint, &*callers, &host, request).await
        };
        let added = match endpoint.method {
            Method::Get => route.get(&path, handler),
            Method::Post => route.post(&path, handler),
            Method::Delete => route.delete(&path, handler),
        };
        added.middleware(LimitBody::bytes(LARGEST_BODY));
    }
}
