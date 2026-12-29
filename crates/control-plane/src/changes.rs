//! What happened in an account, in words. The account page and the emails say the same.

use crate::audit::Action;

/// A change in how someone gets in, in words.
pub fn describe(action: &str, login: &str) -> String {
    let what = |known: Action| action == known.as_str();
    match () {
        () if what(Action::LoginConnected) => format!("{login} was connected"),
        () if what(Action::LoginRemoved) => format!("{login} was disconnected"),
        () if what(Action::LoginGone) => {
            format!("{login} was disconnected, because that account was deleted at {login}")
        }
        () if what(Action::NoWayIn) => {
            "Nothing opens the account any more, so it will be deleted".to_owned()
        }
        () if what(Action::PasskeyAdded) => "A passkey was added".to_owned(),
        () if what(Action::PasskeyRemoved) => "A passkey was removed".to_owned(),
        () if what(Action::PasskeyRefused) => "A passkey was refused, because it may have been copied".to_owned(),
        () if what(Action::TwoFactorOn) => "Two-factor sign-in was turned on".to_owned(),
        () if what(Action::TwoFactorOff) => "Two-factor sign-in was turned off".to_owned(),
        () if what(Action::AppAdded) => "An authenticator app was added".to_owned(),
        () if what(Action::AppRemoved) => "The authenticator app was removed".to_owned(),
        () if what(Action::RecoveryCodesAdded) => "Recovery codes were saved".to_owned(),
        () if what(Action::RecoveryCodesReplaced) => "The recovery codes were replaced".to_owned(),
        () if what(Action::RecoveryCodeUsed) => "A recovery code was used".to_owned(),
        () if what(Action::DeletionAsked) => "Someone asked to delete the account".to_owned(),
        () if what(Action::AccountKept) => "The account was kept, so it won’t be deleted".to_owned(),
        () if what(Action::DeletionDropped) => {
            "The account wasn’t deleted, because you’re the only owner of an organization. Hand it over or delete it, and then ask again".to_owned()
        }
        () if what(Action::ContactChanged) => "The address where we reach you was changed".to_owned(),
        () if what(Action::DataDownloaded) => "Your data was downloaded".to_owned(),
        () if what(Action::ProtectionBegan) => {
            "From now on, a login alone can’t change how you sign in".to_owned()
        }
        () if what(Action::AccountDeleted) => "The account was deleted".to_owned(),
        () if what(Action::SiteNameReleased) => "A site name was released".to_owned(),
        () if what(Action::SiteDeleted) => "A site was deleted".to_owned(),
        () if what(Action::ProtectionUndone) => {
            format!("Every passkey and two-factor sign-in were undone with {login}")
        }
        () => action.replace('_', " "),
    }
}
