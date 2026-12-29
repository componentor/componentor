use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

use laravel::config::Section;

/// Our app at Apple (record 0003, Decision 39). All four or none.
#[derive(Debug, Section)]
pub struct Apple {
    /// The 10 characters that name our membership.
    #[env("APPLE_TEAM_ID")]
    pub team_id: Option<String>,
    /// The identifier of the Services ID, such as `com.example.web`.
    #[env("APPLE_CLIENT_ID")]
    pub client_id: Option<String>,
    /// The 10 characters that name the key below.
    #[env("APPLE_KEY_ID")]
    pub key_id: Option<String>,
    /// What is in the `.p8` file: the text as it is, with `\n` for its line breaks, or the base64 of the file.
    #[env("APPLE_PRIVATE_KEY")]
    pub private_key: Option<PrivateKey>,
}

/// It never shows in a log.
#[derive(Clone)]
pub struct PrivateKey(pub(crate) String);

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateKey(…)")
    }
}

impl FromStr for PrivateKey {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Infallible> {
        Ok(Self(text.to_owned()))
    }
}
