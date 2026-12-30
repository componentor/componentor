//! The users of the site. This is personal data: it needs the permission `read-users`, which an administrator is asked about
//! in a box of its own.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Error, ask};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    /// Such as `editor`.
    pub role: String,
}

/// All of them.
///
/// # Errors
///
/// When the plugin may not, or the person who set it off may not see them.
pub fn all() -> Result<Vec<User>, Error> {
    #[derive(Deserialize)]
    struct Users {
        users: Vec<User>,
    }
    Ok(ask::<Users>(&json!({ "ask": "users" }))?.users)
}
