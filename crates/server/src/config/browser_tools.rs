use laravel::config::Section;

/// Tools for an AI in the browser (record 0005, decision 39a).
#[derive(Debug, Section)]
pub struct BrowserTools {
    /// Until every browser has this, some want a token for the address of the site. Whoever runs the site gets it from the maker
    /// of the browser. It's no secret: browsers get it with every page of the dashboard.
    #[env("BROWSER_TOOLS_TOKEN", default = String::new())]
    pub token: String,
}

impl BrowserTools {
    /// The token, if there is one that can be in a header.
    #[must_use]
    pub fn token(&self) -> Option<&str> {
        let token = self.token.trim();
        let is_fine = |byte: u8| byte.is_ascii_alphanumeric() || b"+/=-_".contains(&byte);
        (!token.is_empty() && token.bytes().all(is_fine)).then_some(token)
    }
}
