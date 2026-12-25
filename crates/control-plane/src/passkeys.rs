//! Passkeys (record 0003, Decisions 42 and 43), for this app's people.

use componentor_accounts::passkeys as shared;
use laravel::session::Session;
use laravel::str::Uuid;
use webauthn_rs_proto::CreationChallengeResponse;

pub use componentor_accounts::passkeys::*;

use crate::people::{self, Asker, Person, Removed};

/// Ask a device to make a passkey that it doesn't have yet.
pub async fn ask_for_new(session: &Session, person: &Person) -> laravel::Result<CreationChallengeResponse> {
    let owner = Owner {
        id: person.id,
        name: &person.name,
        email: &person.email,
        site: "Componentor",
    };
    shared::ask_for_new(session, owner).await
}

/// Take away a passkey. There must be another way in after it: a login whose provider is `on`, or another
/// passkey. The recovery codes go with the last one, unless two-factor sign-in is on.
pub async fn remove(asker: Asker, id: Uuid, on: &[&str]) -> laravel::Result<Removed> {
    let other_way = || async {
        let logins = people::logins(asker.by.person).await?;
        Ok(logins.iter().any(|login| on.contains(&login.provider.as_str())))
    };
    shared::remove(asker, id, other_way).await
}
