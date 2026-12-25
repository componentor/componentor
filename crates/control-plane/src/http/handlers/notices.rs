//! Our notices to everyone (record 0007, Decision 10). The open ones are at the top of every page: see `visitor.rs`.

use laravel::prelude::*;
use laravel::str::Uuid;

use super::pages::not_found;
use super::visitor::{current, go, page, say_with};
use crate::notices;

pub const NOTICES: &str = "/account/notices";
const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";

pub async fn list(session: Session) -> laravel::Result<Response> {
    if current(&session).await?.is_none() {
        return go(SIGN_IN_PAGE);
    }
    page(&session, "notices", data! { notices => notices::all().await? }).await
}

pub async fn close(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !notices::close(person.id, id).await? {
        return not_found().await;
    }
    say_with(&session, "The notice is closed.", "Read it again", NOTICES);
    go(ACCOUNT)
}
