//! The terms of service and the privacy policy. They exist only when there's a way to sign in, because
//! the texts aren't approved yet, and nobody needs them before.

use laravel::config::config;
use laravel::prelude::*;

use super::assets::ASSETS;
use crate::legal::{self, Edition, TERMS, TERMS_IN_NORWEGIAN};

/// The text at this address, as it applies today.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let address = request.uri().path();
    let edition = Edition::now(&config());
    let text = edition.text(address).or_abort(404)?;
    let version = [TERMS, TERMS_IN_NORWEGIAN]
        .contains(&address)
        .then(|| edition.version());
    let before = legal::before(address, &config());
    let seo = legal::seo(address);
    let page = data! { text, version, before };
    Ok(view(
        "site::account.legal",
        data! { assets => &*ASSETS, lang => text.lang, page, seo },
    )
    .render()?
    .into_response())
}

/// A version that doesn't apply any more, at the address of the text and its day.
pub async fn old(request: Request) -> laravel::Result<Response> {
    let (address, day) = request.uri().path().rsplit_once('/').or_abort(404)?;
    let old = legal::old(address, day, &config()).or_abort(404)?;
    let version = [TERMS, TERMS_IN_NORWEGIAN].contains(&address).then_some(day);
    let page = data! { text => old.text, version, next => old.next, address };
    Ok(view(
        "site::account.legal",
        data! { assets => &*ASSETS, lang => old.text.lang, page },
    )
    .render()?
    .into_response())
}
