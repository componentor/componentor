use laravel::prelude::*;

use crate::api;
use crate::http::handlers::status;

/// The public API, versioned under `/api/v1` (Decision 48).
pub fn routes(route: &mut Router) {
    route.get("/v1/status", status::show);
    api::routes(route);
}
