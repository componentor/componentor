use laravel::config::Section;
use laravel::time::civil::Date;

/// The terms and the privacy policy (`src/legal.rs`).
#[derive(Debug, Section)]
pub struct Legal {
    /// The day from which they say how installations of Componentor are counted, such as `2027-01-05`. Without it, the
    /// texts from before that apply, and nobody is counted.
    #[env("COUNTING_WORDS_FROM")]
    pub counting_words_from: Option<Date>,
    /// The day from which the privacy policy also says how installations ask GitHub for new versions. It must be after the
    /// one above, because the policy of that day stays readable as the one before.
    #[env("UPDATE_WORDS_FROM")]
    pub update_words_from: Option<Date>,
    /// The day from which both also name Apple. It must be after the one above. Nobody can sign in with Apple before it, and it counts only
    /// when the settings in `apple.rs` are there too.
    #[env("APPLE_WORDS_FROM")]
    pub apple_words_from: Option<Date>,
    /// The day from which the terms say that sites we host have terms of their own. It must be after the one above.
    #[env("HOSTING_WORDS_FROM")]
    pub hosting_words_from: Option<Date>,
}
