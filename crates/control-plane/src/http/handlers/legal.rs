//! The terms of service and the privacy policy. They exist only when there's a way to sign in, because
//! the texts aren't approved yet, and nobody needs them before.

use laravel::config::config;
use laravel::prelude::*;

use super::assets::ASSETS;
use crate::legal::{Edition, TERMS, TERMS_IN_NORWEGIAN};

/// The text at this address, as it applies today.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let address = request.uri().path();
    let edition = Edition::now(&config());
    let text = edition.text(address).or_abort(404)?;
    let version = [TERMS, TERMS_IN_NORWEGIAN]
        .contains(&address)
        .then(|| edition.version());
    let page = data! { text, version };
    Ok(view(
        "site::account.legal",
        data! { assets => &*ASSETS, lang => text.lang, page },
    )
    .render()?
    .into_response())
}
