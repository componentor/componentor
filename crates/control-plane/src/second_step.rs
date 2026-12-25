//! Two-factor sign-in (record 0003, Decisions 42 to 44), for this app's people.

pub use componentor_accounts::second_step::*;

pub fn setup(secret: &str, email: &str) -> laravel::Result<Setup> {
    componentor_accounts::second_step::setup(secret, email, "Componentor")
}
