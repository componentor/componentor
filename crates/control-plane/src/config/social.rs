use laravel::config::social::{Credentials, Social};
use laravel::config::{self, Env};

/// The apps we have registered at each sign-in provider. A provider without both an ID and a secret
/// is off. The addresses of the providers and our own return addresses are fixed, so no variable can
/// send a sign-in somewhere else.
#[config::section]
fn social(env: &Env) -> Social {
    let client = |key: &str| {
        let prefix = Social::env_prefix(key);
        let setting = |name| {
            env.get::<String>(&format!("{prefix}_{name}"))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let credentials = Credentials {
            client_id: setting("CLIENT_ID")?,
            client_secret: setting("CLIENT_SECRET")?,
            redirect: None,
        };
        Some((key.to_owned(), credentials))
    };

    Social {
        clients: ["google", "github"].into_iter().filter_map(client).collect(),
        ..Social::from_env(&Env::default())
    }
}
