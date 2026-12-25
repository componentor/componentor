use laravel::prelude::*;
use serde_json::{Value, json};

/// That there is an API here. Anybody can ask, so it doesn't say which version this is: with that, a stranger could look
/// for sites with a known hole. The dashboard shows it to those who are signed in.
pub async fn show() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}
